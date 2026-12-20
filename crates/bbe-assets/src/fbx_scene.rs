use std::collections::{BTreeMap, HashMap, HashSet};
use std::f32::consts::FRAC_PI_2;
use std::path::Path;

use bbe_core::{Mat3, Mat4, Quat, Vec3, decompose_mat4_trs_yxz_deg, quat_to_euler_yxz_deg};

use crate::fnv1a_64;
use crate::import_guard::{
    MAX_DECOMPRESSED_BYTES, MAX_INDICES, MAX_NESTING_DEPTH, MAX_VERTICES, checked_alloc_count,
    read_bounded_zlib, safe_resolve_companion_path,
};
use crate::mesh_import::{
    ExtractedTexture, ImportedAnimChannel, ImportedAnimInterpolation, ImportedAnimationClip,
    ImportedBone, ImportedMaterial, ImportedMesh, ImportedScene, ImportedSceneNode,
    ImportedSkeleton, ImportedSubMesh,
};

const FBX_BINARY_MAGIC: &[u8; 21] = b"Kaydara FBX Binary  \0";
const FBX_TICKS_PER_SECOND: f64 = 46_186_158_000.0;
const MAX_TOTAL_DECOMPRESSED_BYTES: u64 = 128 * 1024 * 1024;
const MAX_TOTAL_NODES: usize = 250_000;

struct FbxParseBudget {
    total_nodes: usize,
    total_decompressed_bytes: u64,
}

impl FbxParseBudget {
    fn new() -> Self {
        Self {
            total_nodes: 0,
            total_decompressed_bytes: 0,
        }
    }

    fn record_node(&mut self) -> Result<(), String> {
        self.total_nodes = self
            .total_nodes
            .checked_add(1)
            .ok_or_else(|| "FBX node count overflow".to_string())?;
        if self.total_nodes > MAX_TOTAL_NODES {
            return Err(format!(
                "FBX total node count exceeds limit of {MAX_TOTAL_NODES}"
            ));
        }
        Ok(())
    }

    fn remaining_decompressed_bytes(&self) -> u64 {
        MAX_TOTAL_DECOMPRESSED_BYTES.saturating_sub(self.total_decompressed_bytes)
    }

    fn record_decompressed_bytes(&mut self, added: u64) -> Result<(), String> {
        self.total_decompressed_bytes = self
            .total_decompressed_bytes
            .checked_add(added)
            .ok_or_else(|| "FBX cumulative decompressed byte count overflow".to_string())?;
        if self.total_decompressed_bytes > MAX_TOTAL_DECOMPRESSED_BYTES {
            return Err(format!(
                "FBX cumulative decompressed bytes exceed limit of {MAX_TOTAL_DECOMPRESSED_BYTES}"
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
enum FbxProp {
    Bool(bool),
    I16(i16),
    I32(i32),
    I64(i64),
    F32(f32),
    F64(f64),
    Str(String),
    Bytes(Vec<u8>),
    F32Array(Vec<f32>),
    F64Array(Vec<f64>),
    I32Array(Vec<i32>),
    I64Array(Vec<i64>),
    BoolArray(Vec<bool>),
}

impl FbxProp {
    fn as_i64(&self) -> Option<i64> {
        match self {
            Self::I64(v) => Some(*v),
            Self::I32(v) => Some(i64::from(*v)),
            Self::I16(v) => Some(i64::from(*v)),
            Self::Bool(v) => Some(i64::from(*v)),
            Self::F64(v) if v.is_finite() => Some(*v as i64),
            Self::F32(v) if v.is_finite() => Some(*v as i64),
            _ => None,
        }
    }

    fn as_f64(&self) -> Option<f64> {
        match self {
            Self::F64(v) if v.is_finite() => Some(*v),
            Self::F32(v) if v.is_finite() => Some(f64::from(*v)),
            Self::I64(v) => Some(*v as f64),
            Self::I32(v) => Some(f64::from(*v)),
            Self::I16(v) => Some(f64::from(*v)),
            Self::Bool(v) => Some(if *v { 1.0 } else { 0.0 }),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Bytes(b) => Some(b.as_slice()),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
struct FbxNode {
    name: String,
    props: Vec<FbxProp>,
    children: Vec<FbxNode>,
}

impl FbxNode {
    fn child(&self, name: &str) -> Option<&FbxNode> {
        self.children.iter().find(|c| c.name == name)
    }

    fn extract_f64_array(&self) -> Option<Vec<f64>> {
        if let Some(prop) = self.props.first() {
            match prop {
                FbxProp::F64Array(v) => return Some(v.clone()),
                FbxProp::F32Array(v) => return Some(v.iter().map(|&x| f64::from(x)).collect()),
                FbxProp::I32Array(v) => return Some(v.iter().map(|&x| f64::from(x)).collect()),
                FbxProp::I64Array(v) => return Some(v.iter().map(|&x| x as f64).collect()),
                FbxProp::BoolArray(v) => {
                    return Some(v.iter().map(|&x| if x { 1.0 } else { 0.0 }).collect());
                }
                _ => {}
            }
        }
        if let Some(a_node) = self.child("a") {
            return a_node.extract_f64_array();
        }
        if !self.props.is_empty() {
            let vals: Vec<f64> = self.props.iter().filter_map(FbxProp::as_f64).collect();
            if !vals.is_empty() {
                return Some(vals);
            }
        }
        None
    }

    fn extract_i32_array(&self) -> Option<Vec<i32>> {
        if let Some(prop) = self.props.first() {
            match prop {
                FbxProp::I32Array(v) => return Some(v.clone()),
                FbxProp::I64Array(v) => return Some(v.iter().map(|&x| x as i32).collect()),
                FbxProp::F64Array(v) => return Some(v.iter().map(|&x| x as i32).collect()),
                FbxProp::F32Array(v) => return Some(v.iter().map(|&x| x as i32).collect()),
                FbxProp::BoolArray(v) => return Some(v.iter().map(|&x| i32::from(x)).collect()),
                _ => {}
            }
        }
        if let Some(a_node) = self.child("a") {
            return a_node.extract_i32_array();
        }
        if !self.props.is_empty() {
            let vals: Vec<i32> = self
                .props
                .iter()
                .filter_map(FbxProp::as_i64)
                .map(|x| x as i32)
                .collect();
            if !vals.is_empty() {
                return Some(vals);
            }
        }
        None
    }

    fn extract_i64_array(&self) -> Option<Vec<i64>> {
        if let Some(prop) = self.props.first() {
            match prop {
                FbxProp::I64Array(v) => return Some(v.clone()),
                FbxProp::I32Array(v) => return Some(v.iter().map(|&x| i64::from(x)).collect()),
                FbxProp::F64Array(v) => return Some(v.iter().map(|&x| x as i64).collect()),
                FbxProp::F32Array(v) => return Some(v.iter().map(|&x| x as i64).collect()),
                FbxProp::BoolArray(v) => return Some(v.iter().map(|&x| i64::from(x)).collect()),
                _ => {}
            }
        }
        if let Some(a_node) = self.child("a") {
            return a_node.extract_i64_array();
        }
        if !self.props.is_empty() {
            let vals: Vec<i64> = self.props.iter().filter_map(FbxProp::as_i64).collect();
            if !vals.is_empty() {
                return Some(vals);
            }
        }
        None
    }
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Result<u32, String> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| "FBX unexpected EOF reading u32".to_string())?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64_le(bytes: &[u8], offset: usize) -> Result<u64, String> {
    let slice = bytes
        .get(offset..offset + 8)
        .ok_or_else(|| "FBX unexpected EOF reading u64".to_string())?;
    Ok(u64::from_le_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ]))
}

fn read_f32_le(bytes: &[u8], offset: usize) -> Result<f32, String> {
    Ok(f32::from_bits(read_u32_le(bytes, offset)?))
}

fn parse_fbx_binary(bytes: &[u8]) -> Result<Vec<FbxNode>, String> {
    if bytes.len() < 27 || &bytes[0..21] != FBX_BINARY_MAGIC {
        return Err("invalid FBX binary header".to_string());
    }
    let version = read_u32_le(bytes, 23)?;
    if !(7100..=7700).contains(&version) {
        return Err(format!("unsupported FBX binary version: {version}"));
    }
    let is_64bit = version >= 7500;
    let mut cursor = 27usize;
    let mut budget = FbxParseBudget::new();
    let mut nodes = Vec::new();
    while cursor < bytes.len() {
        match parse_fbx_binary_node(bytes, &mut cursor, bytes.len(), is_64bit, 0, &mut budget)? {
            Some(node) => nodes.push(node),
            None => break,
        }
    }
    Ok(nodes)
}

fn parse_fbx_binary_node(
    bytes: &[u8],
    cursor: &mut usize,
    limit: usize,
    is_64bit: bool,
    depth: usize,
    budget: &mut FbxParseBudget,
) -> Result<Option<FbxNode>, String> {
    if depth > MAX_NESTING_DEPTH {
        return Err(format!(
            "FBX binary nesting depth exceeds limit of {MAX_NESTING_DEPTH}"
        ));
    }
    let header_len = if is_64bit { 25usize } else { 13usize };
    if *cursor + header_len > limit {
        return Ok(None);
    }
    let (end_offset, num_props, prop_list_len, name_len) = if is_64bit {
        let eo = usize::try_from(read_u64_le(bytes, *cursor)?)
            .map_err(|_| "FBX 64-bit end_offset overflow".to_string())?;
        let np = usize::try_from(read_u64_le(bytes, *cursor + 8)?)
            .map_err(|_| "FBX 64-bit property count overflow".to_string())?;
        let pl = usize::try_from(read_u64_le(bytes, *cursor + 16)?)
            .map_err(|_| "FBX 64-bit property list length overflow".to_string())?;
        let nl = bytes[*cursor + 24] as usize;
        (eo, np, pl, nl)
    } else {
        let eo = read_u32_le(bytes, *cursor)? as usize;
        let np = read_u32_le(bytes, *cursor + 4)? as usize;
        let pl = read_u32_le(bytes, *cursor + 8)? as usize;
        let nl = bytes[*cursor + 12] as usize;
        (eo, np, pl, nl)
    };
    *cursor += header_len;

    if end_offset == 0 && num_props == 0 && prop_list_len == 0 && name_len == 0 {
        return Ok(None);
    }
    budget.record_node()?;
    if end_offset < *cursor || end_offset > limit {
        return Err(format!("FBX binary node end_offset {end_offset} out of bounds"));
    }

    let name_end = cursor
        .checked_add(name_len)
        .ok_or_else(|| "FBX binary node name length overflow".to_string())?;
    if name_end > end_offset {
        return Err("FBX binary node name truncated".to_string());
    }
    let name = String::from_utf8_lossy(&bytes[*cursor..name_end]).into_owned();
    *cursor = name_end;

    let props_end = cursor
        .checked_add(prop_list_len)
        .ok_or_else(|| "FBX binary property list length overflow".to_string())?;
    if props_end > end_offset {
        return Err("FBX binary property list truncated".to_string());
    }

    let checked_props = checked_alloc_count(
        num_props,
        std::mem::size_of::<FbxProp>(),
        MAX_DECOMPRESSED_BYTES as usize,
        "fbx node properties",
    )?;
    let mut props = Vec::with_capacity(checked_props.min(1024));
    for _ in 0..checked_props {
        props.push(parse_fbx_binary_prop(bytes, cursor, props_end, budget)?);
    }
    *cursor = props_end;

    let mut children = Vec::new();
    while *cursor < end_offset {
        match parse_fbx_binary_node(bytes, cursor, end_offset, is_64bit, depth + 1, budget)? {
            Some(child) => children.push(child),
            None => break,
        }
    }
    *cursor = end_offset;

    Ok(Some(FbxNode {
        name,
        props,
        children,
    }))
}

fn parse_fbx_binary_prop(
    bytes: &[u8],
    cursor: &mut usize,
    limit: usize,
    budget: &mut FbxParseBudget,
) -> Result<FbxProp, String> {
    if *cursor >= limit {
        return Err("FBX property truncated".to_string());
    }
    let tag = bytes[*cursor];
    *cursor += 1;
    match tag {
        b'C' => {
            if *cursor + 1 > limit {
                return Err("FBX bool property truncated".to_string());
            }
            let v = (bytes[*cursor] & 1) != 0;
            *cursor += 1;
            Ok(FbxProp::Bool(v))
        }
        b'Y' => {
            if *cursor + 2 > limit {
                return Err("FBX i16 property truncated".to_string());
            }
            let v = i16::from_le_bytes([bytes[*cursor], bytes[*cursor + 1]]);
            *cursor += 2;
            Ok(FbxProp::I16(v))
        }
        b'I' => {
            if *cursor + 4 > limit {
                return Err("FBX i32 property truncated".to_string());
            }
            let v = read_u32_le(bytes, *cursor)? as i32;
            *cursor += 4;
            Ok(FbxProp::I32(v))
        }
        b'L' => {
            if *cursor + 8 > limit {
                return Err("FBX i64 property truncated".to_string());
            }
            let v = read_u64_le(bytes, *cursor)? as i64;
            *cursor += 8;
            Ok(FbxProp::I64(v))
        }
        b'F' => {
            if *cursor + 4 > limit {
                return Err("FBX f32 property truncated".to_string());
            }
            let v = read_f32_le(bytes, *cursor)?;
            *cursor += 4;
            Ok(FbxProp::F32(v))
        }
        b'D' => {
            if *cursor + 8 > limit {
                return Err("FBX f64 property truncated".to_string());
            }
            let v = f64::from_bits(read_u64_le(bytes, *cursor)?);
            *cursor += 8;
            Ok(FbxProp::F64(v))
        }
        b'S' => {
            if *cursor + 4 > limit {
                return Err("FBX string length truncated".to_string());
            }
            let len = read_u32_le(bytes, *cursor)? as usize;
            *cursor += 4;
            checked_alloc_count(len, 1, MAX_DECOMPRESSED_BYTES as usize, "fbx string")?;
            let end = cursor
                .checked_add(len)
                .ok_or_else(|| "FBX string length overflow".to_string())?;
            if end > limit {
                return Err("FBX string payload truncated".to_string());
            }
            let s = String::from_utf8_lossy(&bytes[*cursor..end]).into_owned();
            *cursor = end;
            Ok(FbxProp::Str(s))
        }
        b'R' => {
            if *cursor + 4 > limit {
                return Err("FBX raw length truncated".to_string());
            }
            let len = read_u32_le(bytes, *cursor)? as usize;
            *cursor += 4;
            checked_alloc_count(len, 1, MAX_DECOMPRESSED_BYTES as usize, "fbx raw bytes")?;
            let end = cursor
                .checked_add(len)
                .ok_or_else(|| "FBX raw length overflow".to_string())?;
            if end > limit {
                return Err("FBX raw payload truncated".to_string());
            }
            let data = bytes[*cursor..end].to_vec();
            *cursor = end;
            Ok(FbxProp::Bytes(data))
        }
        b'f' | b'd' | b'l' | b'i' | b'b' | b'c' => {
            if *cursor + 12 > limit {
                return Err("FBX array header truncated".to_string());
            }
            let array_len = read_u32_le(bytes, *cursor)? as usize;
            let encoding = read_u32_le(bytes, *cursor + 4)?;
            let compressed_len = read_u32_le(bytes, *cursor + 8)? as usize;
            *cursor += 12;
            let end = cursor
                .checked_add(compressed_len)
                .ok_or_else(|| "FBX array payload length overflow".to_string())?;
            if end > limit {
                return Err("FBX array payload truncated".to_string());
            }
            let raw_slice = &bytes[*cursor..end];
            *cursor = end;

            let elem_size = match tag {
                b'b' | b'c' => 1usize,
                b'f' | b'i' => 4usize,
                b'd' | b'l' => 8usize,
                _ => unreachable!(),
            };
            checked_alloc_count(
                array_len,
                elem_size,
                MAX_DECOMPRESSED_BYTES as usize,
                "fbx array",
            )?;
            let expected_bytes = array_len * elem_size;
            let remaining = budget.remaining_decompressed_bytes();
            if (expected_bytes as u64) > remaining {
                return Err(format!(
                    "FBX cumulative decompressed bytes exceed limit of {MAX_TOTAL_DECOMPRESSED_BYTES}"
                ));
            }
            let max_for_this = MAX_DECOMPRESSED_BYTES.min(remaining);

            let decoded: Vec<u8> = match encoding {
                0 => {
                    budget.record_decompressed_bytes(raw_slice.len() as u64)?;
                    raw_slice.to_vec()
                }
                1 => {
                    let buf = read_bounded_zlib(raw_slice, max_for_this)?;
                    budget.record_decompressed_bytes(buf.len() as u64)?;
                    buf
                }
                other => return Err(format!("unsupported FBX array encoding: {other}")),
            };

            if decoded.len() < expected_bytes {
                return Err("FBX decoded array shorter than declared length".to_string());
            }

            match tag {
                b'f' => {
                    let mut out = Vec::with_capacity(array_len);
                    for i in 0..array_len {
                        out.push(read_f32_le(&decoded, i * 4)?);
                    }
                    Ok(FbxProp::F32Array(out))
                }
                b'd' => {
                    let mut out = Vec::with_capacity(array_len);
                    for i in 0..array_len {
                        out.push(f64::from_bits(read_u64_le(&decoded, i * 8)?));
                    }
                    Ok(FbxProp::F64Array(out))
                }
                b'i' => {
                    let mut out = Vec::with_capacity(array_len);
                    for i in 0..array_len {
                        out.push(read_u32_le(&decoded, i * 4)? as i32);
                    }
                    Ok(FbxProp::I32Array(out))
                }
                b'l' => {
                    let mut out = Vec::with_capacity(array_len);
                    for i in 0..array_len {
                        out.push(read_u64_le(&decoded, i * 8)? as i64);
                    }
                    Ok(FbxProp::I64Array(out))
                }
                b'b' | b'c' => {
                    let out = decoded[..array_len].iter().map(|&b| (b & 1) != 0).collect();
                    Ok(FbxProp::BoolArray(out))
                }
                _ => unreachable!(),
            }
        }
        other => Err(format!("unsupported FBX property type byte: 0x{other:02x}")),
    }
}

struct FbxAsciiParser<'a> {
    bytes: &'a [u8],
    pos: usize,
    budget: FbxParseBudget,
}

impl<'a> FbxAsciiParser<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            pos: 0,
            budget: FbxParseBudget::new(),
        }
    }

    fn skip_ws_and_comments(&mut self) {
        loop {
            while let Some(&b) = self.bytes.get(self.pos) {
                if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if self.bytes.get(self.pos) == Some(&b';') {
                while let Some(&b) = self.bytes.get(self.pos) {
                    self.pos += 1;
                    if b == b'\n' {
                        break;
                    }
                }
            } else {
                break;
            }
        }
    }

    fn skip_horizontal_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_nodes(&mut self, stop_at_brace: bool, depth: usize) -> Result<Vec<FbxNode>, String> {
        if depth > MAX_NESTING_DEPTH {
            return Err(format!(
                "ASCII FBX nesting depth exceeds limit of {MAX_NESTING_DEPTH}"
            ));
        }
        let mut nodes = Vec::new();
        loop {
            self.skip_ws_and_comments();
            match self.peek() {
                None => break,
                Some(b'}') => {
                    if stop_at_brace {
                        self.pos += 1;
                    }
                    break;
                }
                _ => {}
            }
            self.budget.record_node()?;
            let name = self.parse_identifier()?;
            self.skip_horizontal_ws();
            if self.peek() != Some(b':') {
                return Err(format!("ASCII FBX expected ':' after '{name}'"));
            }
            self.pos += 1;

            if name == "a" {
                let prop = self.parse_ascii_number_array()?;
                nodes.push(FbxNode {
                    name,
                    props: vec![prop],
                    children: Vec::new(),
                });
                continue;
            }

            let mut props = Vec::new();
            let mut children = Vec::new();
            loop {
                self.skip_horizontal_ws();
                match self.peek() {
                    None | Some(b'\n') | Some(b'\r') | Some(b';') | Some(b'}') => break,
                    Some(b'{') => {
                        self.pos += 1;
                        children = self.parse_nodes(true, depth + 1)?;
                        break;
                    }
                    Some(b',') => {
                        self.pos += 1;
                        self.skip_ws_and_comments();
                    }
                    Some(b'"') => {
                        props.push(FbxProp::Str(self.parse_string()?));
                    }
                    Some(b'*') => {
                        self.pos += 1;
                        let hint = self.parse_token_until_delim();
                        if let Ok(count) = hint.parse::<usize>() {
                            checked_alloc_count(
                                count,
                                8,
                                MAX_DECOMPRESSED_BYTES as usize,
                                "ascii fbx array header",
                            )?;
                        }
                    }
                    Some(_) => {
                        let tok = self.parse_token_until_delim();
                        if !tok.is_empty() {
                            if let Ok(iv) = tok.parse::<i64>() {
                                props.push(FbxProp::I64(iv));
                            } else if let Ok(fv) = tok.parse::<f64>() {
                                props.push(FbxProp::F64(fv));
                            } else {
                                props.push(FbxProp::Str(tok));
                            }
                        }
                    }
                }
            }

            nodes.push(FbxNode {
                name,
                props,
                children,
            });
        }
        Ok(nodes)
    }

    fn parse_identifier(&mut self) -> Result<String, String> {
        let start = self.pos;
        while let Some(&b) = self.bytes.get(self.pos) {
            if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-') {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(format!("ASCII FBX expected identifier at byte {}", self.pos));
        }
        Ok(String::from_utf8_lossy(&self.bytes[start..self.pos]).into_owned())
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.pos += 1;
        let start = self.pos;
        while let Some(&b) = self.bytes.get(self.pos) {
            if b == b'"' {
                let s = String::from_utf8_lossy(&self.bytes[start..self.pos]).into_owned();
                self.pos += 1;
                return Ok(s);
            }
            self.pos += 1;
        }
        Err("ASCII FBX unterminated string".to_string())
    }

    fn parse_token_until_delim(&mut self) -> String {
        let start = self.pos;
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b',' | b'{' | b'}' | b'\n' | b'\r' | b';' | b' ' | b'\t') {
                break;
            }
            self.pos += 1;
        }
        String::from_utf8_lossy(&self.bytes[start..self.pos]).into_owned()
    }

    fn parse_ascii_number_array(&mut self) -> Result<FbxProp, String> {
        let mut ints: Vec<i64> = Vec::new();
        let mut floats: Vec<f64> = Vec::new();
        let mut all_ints = true;
        loop {
            self.skip_ws_and_comments();
            match self.peek() {
                None | Some(b'}') => break,
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b) if b.is_ascii_digit() || matches!(b, b'-' | b'+' | b'.') => {
                    let tok = self.parse_token_until_delim();
                    if all_ints {
                        if let Ok(iv) = tok.parse::<i64>() {
                            ints.push(iv);
                            checked_alloc_count(
                                ints.len(),
                                8,
                                MAX_DECOMPRESSED_BYTES as usize,
                                "ascii fbx i64 array",
                            )?;
                            continue;
                        }
                        all_ints = false;
                        floats.reserve(ints.len() + 1);
                        for iv in ints.drain(..) {
                            floats.push(iv as f64);
                        }
                    }
                    let fv = tok
                        .parse::<f64>()
                        .map_err(|_| format!("ASCII FBX invalid array number '{tok}'"))?;
                    floats.push(fv);
                    checked_alloc_count(
                        floats.len(),
                        8,
                        MAX_DECOMPRESSED_BYTES as usize,
                        "ascii fbx f64 array",
                    )?;
                }
                _ => break,
            }
        }
        if all_ints {
            Ok(FbxProp::I64Array(ints))
        } else {
            Ok(FbxProp::F64Array(floats))
        }
    }
}

fn parse_fbx_ascii(bytes: &[u8]) -> Result<Vec<FbxNode>, String> {
    let mut parser = FbxAsciiParser::new(bytes);
    parser.parse_nodes(false, 0)
}

fn clean_fbx_name(raw: &str) -> String {
    let before_nul = raw.split('\0').next().unwrap_or(raw);
    let after_scope = match before_nul.rsplit_once("::") {
        Some((_, suffix)) => suffix,
        None => before_nul,
    };
    after_scope.trim().to_string()
}

fn safe_mat4_inverse(m: Mat4) -> Mat4 {
    let sx = m.x_axis.truncate().length();
    let sy = m.y_axis.truncate().length();
    let sz = m.z_axis.truncate().length();
    let scale_cube = sx * sy * sz;
    let det_abs = m.determinant().abs();
    if scale_cube.is_finite()
        && scale_cube > 0.0
        && det_abs > 1e-24
        && (det_abs / scale_cube) > 1e-6
    {
        let inv = m.inverse();
        if inv.is_finite() {
            return inv;
        }
    }
    Mat4::IDENTITY
}

fn safe_quat_from_mat4(m: &Mat4) -> Quat {
    if !m.is_finite() {
        return Quat::IDENTITY;
    }
    let q = Quat::from_mat4(m);
    let len_sq = q.length_squared();
    if q.is_finite() && len_sq.is_finite() && len_sq > 1e-12 {
        q.normalize()
    } else {
        Quat::IDENTITY
    }
}

fn fbx_euler_matrix(deg: Vec3, order: i32) -> Mat4 {
    let dx = if deg.x.is_finite() { deg.x } else { 0.0 };
    let dy = if deg.y.is_finite() { deg.y } else { 0.0 };
    let dz = if deg.z.is_finite() { deg.z } else { 0.0 };
    let rx = Mat4::from_rotation_x(dx.to_radians());
    let ry = Mat4::from_rotation_y(dy.to_radians());
    let rz = Mat4::from_rotation_z(dz.to_radians());
    match order {
        1 => ry * rz * rx,
        2 => rx * rz * ry,
        3 => rz * rx * ry,
        4 => ry * rx * rz,
        5 => rx * ry * rz,
        _ => rz * ry * rx,
    }
}

fn fbx_axis_unit(axis: i64, sign: i64) -> Vec3 {
    let s = if sign < 0 { -1.0 } else { 1.0 };
    match axis {
        0 => Vec3::new(s, 0.0, 0.0),
        1 => Vec3::new(0.0, s, 0.0),
        2 => Vec3::new(0.0, 0.0, s),
        _ => Vec3::new(0.0, s, 0.0),
    }
}

fn parse_global_settings_matrix(nodes: &[FbxNode]) -> Mat4 {
    let mut up_axis = 1i64;
    let mut up_sign = 1i64;
    let mut front_axis = 2i64;
    let mut front_sign = 1i64;
    let mut coord_axis = 0i64;
    let mut coord_sign = 1i64;
    let mut has_front_or_coord = false;
    let mut unit_scale = 0.01f32;

    if let Some(gs) = nodes.iter().find(|n| n.name == "GlobalSettings") {
        let prop_block = gs.child("Properties70").or_else(|| gs.child("Properties60"));
        if let Some(pb) = prop_block {
            let val_idx = if pb.name == "Properties70" { 4usize } else { 3usize };
            for p in &pb.children {
                if (p.name != "P" && p.name != "Property") || p.props.len() <= val_idx {
                    continue;
                }
                match p.props[0].as_str() {
                    Some("UpAxis") => {
                        if let Some(v) = p.props[val_idx].as_i64() {
                            up_axis = v;
                        }
                    }
                    Some("UpAxisSign") => {
                        if let Some(v) = p.props[val_idx].as_i64() {
                            up_sign = v;
                        }
                    }
                    Some("FrontAxis") => {
                        if let Some(v) = p.props[val_idx].as_i64() {
                            front_axis = v;
                            has_front_or_coord = true;
                        }
                    }
                    Some("FrontAxisSign") => {
                        if let Some(v) = p.props[val_idx].as_i64() {
                            front_sign = v;
                            has_front_or_coord = true;
                        }
                    }
                    Some("CoordAxis") => {
                        if let Some(v) = p.props[val_idx].as_i64() {
                            coord_axis = v;
                            has_front_or_coord = true;
                        }
                    }
                    Some("CoordAxisSign") => {
                        if let Some(v) = p.props[val_idx].as_i64() {
                            coord_sign = v;
                            has_front_or_coord = true;
                        }
                    }
                    Some("UnitScaleFactor") => {
                        if let Some(v) = p.props[val_idx].as_f64() {
                            let s = (v as f32) * 0.01;
                            if s.is_finite() && s > 0.0 {
                                unit_scale = s;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    let axis_mat = if has_front_or_coord
        && up_axis != front_axis
        && up_axis != coord_axis
        && front_axis != coord_axis
        && (0..=2).contains(&up_axis)
        && (0..=2).contains(&front_axis)
        && (0..=2).contains(&coord_axis)
    {
        let right = fbx_axis_unit(coord_axis, coord_sign);
        let up = fbx_axis_unit(up_axis, up_sign);
        let front = fbx_axis_unit(front_axis, front_sign);
        let rot3 = Mat3::from_cols(
            Vec3::new(right.x, up.x, front.x),
            Vec3::new(right.y, up.y, front.y),
            Vec3::new(right.z, up.z, front.z),
        );
        Mat4::from_mat3(rot3)
    } else {
        match up_axis {
            2 => {
                if up_sign >= 0 {
                    Mat4::from_rotation_x(-FRAC_PI_2)
                } else {
                    Mat4::from_rotation_x(FRAC_PI_2)
                }
            }
            0 => {
                if up_sign >= 0 {
                    Mat4::from_rotation_z(FRAC_PI_2)
                } else {
                    Mat4::from_rotation_z(-FRAC_PI_2)
                }
            }
            1 => {
                if up_sign < 0 {
                    Mat4::from_rotation_x(std::f32::consts::PI)
                } else {
                    Mat4::IDENTITY
                }
            }
            _ => Mat4::IDENTITY,
        }
    };

    axis_mat * Mat4::from_scale(Vec3::splat(unit_scale))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FbxMappingMode {
    ByControlPoint,
    ByPolygonVertex,
    ByPolygon,
    AllSame,
}

impl FbxMappingMode {
    fn from_str(s: &str) -> Self {
        match s {
            "ByVertice" | "ByVertex" | "ByControlPoint" => Self::ByControlPoint,
            "ByPolygon" => Self::ByPolygon,
            "AllSame" => Self::AllSame,
            _ => Self::ByPolygonVertex,
        }
    }
}

#[derive(Clone, Debug)]
struct FbxLayerVec3 {
    mapping: FbxMappingMode,
    values: Vec<[f32; 3]>,
    indices: Option<Vec<i32>>,
}

#[derive(Clone, Debug)]
struct FbxLayerVec2 {
    mapping: FbxMappingMode,
    values: Vec<[f32; 2]>,
    indices: Option<Vec<i32>>,
}

#[derive(Clone, Debug)]
struct FbxMaterialLayer {
    mapping: FbxMappingMode,
    indices: Vec<i32>,
}

#[derive(Clone, Debug)]
struct FbxGeometry {
    id: i64,
    name: String,
    positions: Vec<[f32; 3]>,
    polygon_vertex_indices: Vec<i32>,
    normals: Option<FbxLayerVec3>,
    uvs: Option<FbxLayerVec2>,
    colors: Option<FbxLayerVec3>,
    materials: Option<FbxMaterialLayer>,
}

#[derive(Clone, Debug)]
struct FbxModel {
    id: i64,
    name: String,
    subclass: String,
    lcl_translation: Vec3,
    rotation_offset: Vec3,
    rotation_pivot: Vec3,
    pre_rotation_deg: Vec3,
    lcl_rotation_deg: Vec3,
    rotation_order: i32,
    post_rotation_deg: Vec3,
    scaling_offset: Vec3,
    scaling_pivot: Vec3,
    lcl_scaling: Vec3,
    geom_translation: Vec3,
    geom_rotation_deg: Vec3,
    geom_scaling: Vec3,
}

impl FbxModel {
    fn new(id: i64, name: String, subclass: String) -> Self {
        Self {
            id,
            name,
            subclass,
            lcl_translation: Vec3::ZERO,
            rotation_offset: Vec3::ZERO,
            rotation_pivot: Vec3::ZERO,
            pre_rotation_deg: Vec3::ZERO,
            lcl_rotation_deg: Vec3::ZERO,
            rotation_order: 0,
            post_rotation_deg: Vec3::ZERO,
            scaling_offset: Vec3::ZERO,
            scaling_pivot: Vec3::ZERO,
            lcl_scaling: Vec3::ONE,
            geom_translation: Vec3::ZERO,
            geom_rotation_deg: Vec3::ZERO,
            geom_scaling: Vec3::ONE,
        }
    }

    fn local_matrix(&self) -> Mat4 {
        let t = Mat4::from_translation(self.lcl_translation);
        let r_off = Mat4::from_translation(self.rotation_offset);
        let r_piv = Mat4::from_translation(self.rotation_pivot);
        let r_piv_inv = Mat4::from_translation(-self.rotation_pivot);
        let r_pre = fbx_euler_matrix(self.pre_rotation_deg, 0);
        let r_lcl = fbx_euler_matrix(self.lcl_rotation_deg, self.rotation_order);
        let r_post_inv = safe_mat4_inverse(fbx_euler_matrix(self.post_rotation_deg, 0));
        let s_off = Mat4::from_translation(self.scaling_offset);
        let s_piv = Mat4::from_translation(self.scaling_pivot);
        let s_piv_inv = Mat4::from_translation(-self.scaling_pivot);
        let s_lcl = Mat4::from_scale(self.lcl_scaling);
        t * r_off * r_piv * r_pre * r_lcl * r_post_inv * r_piv_inv * s_off * s_piv * s_lcl * s_piv_inv
    }

    fn geometric_matrix(&self) -> Mat4 {
        let t = Mat4::from_translation(self.geom_translation);
        let r = fbx_euler_matrix(self.geom_rotation_deg, 0);
        let s = Mat4::from_scale(self.geom_scaling);
        t * r * s
    }

    fn is_bone_kind(&self) -> bool {
        matches!(self.subclass.as_str(), "LimbNode" | "Limb" | "Root")
    }
}

#[derive(Clone, Debug)]
struct FbxCluster {
    id: i64,
    indexes: Vec<i32>,
    weights: Vec<f64>,
    transform: Mat4,
    transform_link: Mat4,
}

#[derive(Clone, Debug)]
struct FbxTextureDef {
    id: i64,
    name: String,
    rel_filename: Option<String>,
}

#[derive(Clone, Debug)]
struct FbxVideoDef {
    id: i64,
    name: String,
    rel_filename: Option<String>,
    content: Option<Vec<u8>>,
}

#[derive(Clone, Debug)]
struct FbxAnimStack {
    id: i64,
    name: String,
}

#[derive(Clone, Debug)]
struct FbxAnimCurveNode {
    id: i64,
    default_xyz: [f32; 3],
    has_default: [bool; 3],
}

#[derive(Clone, Debug)]
struct FbxAnimCurve {
    id: i64,
    times_secs: Vec<f32>,
    values: Vec<f32>,
}

fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let len_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if len_sq > 1e-12 && len_sq.is_finite() {
        let inv = len_sq.sqrt().recip();
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        [0.0, 1.0, 0.0]
    }
}

fn parse_fbx_geometry_node(node: &FbxNode, fallback_id: i64) -> Result<Option<FbxGeometry>, String> {
    let id = node
        .props
        .first()
        .and_then(FbxProp::as_i64)
        .unwrap_or(fallback_id);
    let name = node
        .props
        .get(1)
        .and_then(FbxProp::as_str)
        .map(clean_fbx_name)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Geometry_{id}"));

    let Some(verts_flat) = node.child("Vertices").and_then(FbxNode::extract_f64_array) else {
        return Ok(None);
    };
    let Some(poly_indices) = node
        .child("PolygonVertexIndex")
        .and_then(FbxNode::extract_i32_array)
    else {
        return Ok(None);
    };
    if verts_flat.len() < 9 || poly_indices.len() < 3 {
        return Ok(None);
    }

    let vert_count = verts_flat.len() / 3;
    if vert_count > MAX_VERTICES {
        return Err(format!(
            "FBX geometry '{name}' vertex count {vert_count} exceeds limit of {MAX_VERTICES}"
        ));
    }
    if poly_indices.len() > MAX_INDICES {
        return Err(format!(
            "FBX geometry '{name}' index count {} exceeds limit of {MAX_INDICES}",
            poly_indices.len()
        ));
    }

    let mut positions = Vec::with_capacity(vert_count);
    for tri in verts_flat.chunks_exact(3) {
        positions.push([tri[0] as f32, tri[1] as f32, tri[2] as f32]);
    }

    let normals = node.child("LayerElementNormal").and_then(|ln| {
        let mapping = ln
            .child("MappingInformationType")
            .and_then(|n| n.props.first())
            .and_then(FbxProp::as_str)
            .unwrap_or("ByPolygonVertex");
        let reference = ln
            .child("ReferenceInformationType")
            .and_then(|n| n.props.first())
            .and_then(FbxProp::as_str)
            .unwrap_or("Direct");
        let raw = ln.child("Normals")?.extract_f64_array()?;
        let values: Vec<[f32; 3]> = raw
            .chunks_exact(3)
            .map(|c| normalize3([c[0] as f32, c[1] as f32, c[2] as f32]))
            .collect();
        if values.is_empty() {
            return None;
        }
        let indices = if reference == "IndexToDirect" {
            ln.child("NormalsIndex").and_then(FbxNode::extract_i32_array)
        } else {
            None
        };
        Some(FbxLayerVec3 {
            mapping: FbxMappingMode::from_str(mapping),
            values,
            indices,
        })
    });

    let uvs = node.child("LayerElementUV").and_then(|lu| {
        let mapping = lu
            .child("MappingInformationType")
            .and_then(|n| n.props.first())
            .and_then(FbxProp::as_str)
            .unwrap_or("ByPolygonVertex");
        let reference = lu
            .child("ReferenceInformationType")
            .and_then(|n| n.props.first())
            .and_then(FbxProp::as_str)
            .unwrap_or("Direct");
        let raw = lu.child("UV")?.extract_f64_array()?;
        let values: Vec<[f32; 2]> = raw
            .chunks_exact(2)
            .map(|c| [c[0] as f32, 1.0 - (c[1] as f32)])
            .collect();
        if values.is_empty() {
            return None;
        }
        let indices = if reference == "IndexToDirect" {
            lu.child("UVIndex").and_then(FbxNode::extract_i32_array)
        } else {
            None
        };
        Some(FbxLayerVec2 {
            mapping: FbxMappingMode::from_str(mapping),
            values,
            indices,
        })
    });

    let colors = node.child("LayerElementColor").and_then(|lc| {
        let mapping = lc
            .child("MappingInformationType")
            .and_then(|n| n.props.first())
            .and_then(FbxProp::as_str)
            .unwrap_or("ByPolygonVertex");
        let reference = lc
            .child("ReferenceInformationType")
            .and_then(|n| n.props.first())
            .and_then(FbxProp::as_str)
            .unwrap_or("Direct");
        let raw = lc.child("Colors")?.extract_f64_array()?;
        let values: Vec<[f32; 3]> = if raw.len() % 4 == 0 {
            raw.chunks_exact(4)
                .map(|c| {
                    [
                        (c[0] as f32).clamp(0.0, 1.0),
                        (c[1] as f32).clamp(0.0, 1.0),
                        (c[2] as f32).clamp(0.0, 1.0),
                    ]
                })
                .collect()
        } else {
            raw.chunks_exact(3)
                .map(|c| {
                    [
                        (c[0] as f32).clamp(0.0, 1.0),
                        (c[1] as f32).clamp(0.0, 1.0),
                        (c[2] as f32).clamp(0.0, 1.0),
                    ]
                })
                .collect()
        };
        if values.is_empty() {
            return None;
        }
        let indices = if reference == "IndexToDirect" {
            lc.child("ColorIndex").and_then(FbxNode::extract_i32_array)
        } else {
            None
        };
        Some(FbxLayerVec3 {
            mapping: FbxMappingMode::from_str(mapping),
            values,
            indices,
        })
    });

    let materials = node.child("LayerElementMaterial").and_then(|lm| {
        let mapping = lm
            .child("MappingInformationType")
            .and_then(|n| n.props.first())
            .and_then(FbxProp::as_str)
            .unwrap_or("ByPolygon");
        let indices = lm.child("Materials")?.extract_i32_array()?;
        if indices.is_empty() {
            return None;
        }
        Some(FbxMaterialLayer {
            mapping: FbxMappingMode::from_str(mapping),
            indices,
        })
    });

    Ok(Some(FbxGeometry {
        id,
        name,
        positions,
        polygon_vertex_indices: poly_indices,
        normals,
        uvs,
        colors,
        materials,
    }))
}

fn parse_fbx_model_node(node: &FbxNode, fallback_id: i64) -> FbxModel {
    let id = node
        .props
        .first()
        .and_then(FbxProp::as_i64)
        .unwrap_or(fallback_id);
    let name = node
        .props
        .get(1)
        .and_then(FbxProp::as_str)
        .map(clean_fbx_name)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Node_{id}"));
    let subclass = node
        .props
        .get(2)
        .and_then(FbxProp::as_str)
        .unwrap_or("Null")
        .to_string();

    let mut model = FbxModel::new(id, name, subclass);
    let prop_block = node
        .child("Properties70")
        .or_else(|| node.child("Properties60"));
    if let Some(pb) = prop_block {
        let val_idx = if pb.name == "Properties70" { 4usize } else { 3usize };
        for p in &pb.children {
            if (p.name != "P" && p.name != "Property") || p.props.len() <= val_idx {
                continue;
            }
            let Some(prop_name) = p.props[0].as_str() else {
                continue;
            };
            if prop_name == "RotationOrder" {
                if let Some(ord) = p.props[val_idx].as_i64() {
                    model.rotation_order = ord as i32;
                }
                continue;
            }
            if p.props.len() < val_idx + 3 {
                continue;
            }
            let (Some(x), Some(y), Some(z)) = (
                p.props[val_idx].as_f64(),
                p.props[val_idx + 1].as_f64(),
                p.props[val_idx + 2].as_f64(),
            ) else {
                continue;
            };
            let v = Vec3::new(x as f32, y as f32, z as f32);
            match prop_name {
                "Lcl Translation" => model.lcl_translation = v,
                "RotationOffset" => model.rotation_offset = v,
                "RotationPivot" => model.rotation_pivot = v,
                "PreRotation" => model.pre_rotation_deg = v,
                "Lcl Rotation" => model.lcl_rotation_deg = v,
                "PostRotation" => model.post_rotation_deg = v,
                "ScalingOffset" => model.scaling_offset = v,
                "ScalingPivot" => model.scaling_pivot = v,
                "Lcl Scaling" => model.lcl_scaling = v,
                "GeometricTranslation" => model.geom_translation = v,
                "GeometricRotation" => model.geom_rotation_deg = v,
                "GeometricScaling" => model.geom_scaling = v,
                _ => {}
            }
        }
    }
    model
}

fn parse_fbx_material_node(node: &FbxNode, fallback_id: i64) -> (i64, ImportedMaterial) {
    let id = node
        .props
        .first()
        .and_then(FbxProp::as_i64)
        .unwrap_or(fallback_id);
    let name = node
        .props
        .get(1)
        .and_then(FbxProp::as_str)
        .map(clean_fbx_name)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Material_{id}"));

    let mut mat = ImportedMaterial {
        name,
        ..Default::default()
    };
    let mut has_explicit_roughness = false;
    let mut has_explicit_opacity = false;
    let mut shininess: Option<f32> = None;
    let mut transparency: Option<f32> = None;

    let prop_block = node
        .child("Properties70")
        .or_else(|| node.child("Properties60"));
    if let Some(pb) = prop_block {
        let val_idx = if pb.name == "Properties70" { 4usize } else { 3usize };
        for p in &pb.children {
            if (p.name != "P" && p.name != "Property") || p.props.len() <= val_idx {
                continue;
            }
            let Some(prop_name) = p.props[0].as_str() else {
                continue;
            };
            match prop_name {
                "DiffuseColor" | "Diffuse" | "BaseColor" => {
                    if p.props.len() >= val_idx + 3 {
                        if let (Some(r), Some(g), Some(b)) = (
                            p.props[val_idx].as_f64(),
                            p.props[val_idx + 1].as_f64(),
                            p.props[val_idx + 2].as_f64(),
                        ) {
                            mat.base_color[0] = (r as f32).clamp(0.0, 1.0);
                            mat.base_color[1] = (g as f32).clamp(0.0, 1.0);
                            mat.base_color[2] = (b as f32).clamp(0.0, 1.0);
                        }
                    }
                }
                "EmissiveColor" | "Emissive" => {
                    if p.props.len() >= val_idx + 3 {
                        if let (Some(r), Some(g), Some(b)) = (
                            p.props[val_idx].as_f64(),
                            p.props[val_idx + 1].as_f64(),
                            p.props[val_idx + 2].as_f64(),
                        ) {
                            mat.emissive = [
                                (r as f32).max(0.0),
                                (g as f32).max(0.0),
                                (b as f32).max(0.0),
                            ];
                        }
                    }
                }
                "EmissiveFactor" => {
                    if let Some(v) = p.props[val_idx].as_f64() {
                        mat.emissive_strength = (v as f32).max(0.0);
                    }
                }
                "Roughness" => {
                    if let Some(v) = p.props[val_idx].as_f64() {
                        mat.roughness = (v as f32).clamp(0.0, 1.0);
                        has_explicit_roughness = true;
                    }
                }
                "Shininess" | "ShininessExponent" => {
                    if let Some(v) = p.props[val_idx].as_f64() {
                        shininess = Some(v as f32);
                    }
                }
                "Metalness" | "Metallic" => {
                    if let Some(v) = p.props[val_idx].as_f64() {
                        mat.metallic = (v as f32).clamp(0.0, 1.0);
                    }
                }
                "Opacity" => {
                    if let Some(v) = p.props[val_idx].as_f64() {
                        mat.opacity = (v as f32).clamp(0.0, 1.0);
                        has_explicit_opacity = true;
                    }
                }
                "TransparencyFactor" => {
                    if let Some(v) = p.props[val_idx].as_f64() {
                        transparency = Some(v as f32);
                    }
                }
                _ => {}
            }
        }
    }

    if !has_explicit_roughness {
        if let Some(sh) = shininess {
            mat.roughness = (2.0 / (sh.max(0.0) + 2.0)).powf(0.25).clamp(0.04, 1.0);
        }
    }
    if !has_explicit_opacity {
        if let Some(tr) = transparency {
            mat.opacity = (1.0 - tr).clamp(0.0, 1.0);
        }
    }
    mat.base_color[3] = mat.opacity;
    if mat.opacity < 0.999 {
        mat.alpha_mode = 2;
    }

    (id, mat)
}

fn parse_fbx_texture_node(node: &FbxNode, fallback_id: i64) -> FbxTextureDef {
    let id = node
        .props
        .first()
        .and_then(FbxProp::as_i64)
        .unwrap_or(fallback_id);
    let name = node
        .props
        .get(1)
        .and_then(FbxProp::as_str)
        .map(clean_fbx_name)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Texture_{id}"));
    let rel_filename = node
        .child("RelativeFilename")
        .or_else(|| node.child("FileName"))
        .and_then(|n| n.props.first())
        .and_then(FbxProp::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    FbxTextureDef {
        id,
        name,
        rel_filename,
    }
}

fn parse_fbx_video_node(node: &FbxNode, fallback_id: i64) -> FbxVideoDef {
    let id = node
        .props
        .first()
        .and_then(FbxProp::as_i64)
        .unwrap_or(fallback_id);
    let name = node
        .props
        .get(1)
        .and_then(FbxProp::as_str)
        .map(clean_fbx_name)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Video_{id}"));
    let rel_filename = node
        .child("RelativeFilename")
        .or_else(|| node.child("Filename"))
        .and_then(|n| n.props.first())
        .and_then(FbxProp::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let content = node
        .child("Content")
        .and_then(|n| n.props.first())
        .and_then(FbxProp::as_bytes)
        .filter(|b| !b.is_empty())
        .map(|b| b.to_vec());
    FbxVideoDef {
        id,
        name,
        rel_filename,
        content,
    }
}

fn parse_fbx_mat4_child(node: &FbxNode, child_name: &str) -> Mat4 {
    let Some(vals) = node.child(child_name).and_then(FbxNode::extract_f64_array) else {
        return Mat4::IDENTITY;
    };
    if vals.len() < 16 {
        return Mat4::IDENTITY;
    }
    let mut arr = [0.0f32; 16];
    for i in 0..16 {
        arr[i] = vals[i] as f32;
    }
    Mat4::from_cols_array(&arr)
}

fn parse_fbx_cluster_node(node: &FbxNode, fallback_id: i64) -> FbxCluster {
    let id = node
        .props
        .first()
        .and_then(FbxProp::as_i64)
        .unwrap_or(fallback_id);
    let indexes = node
        .child("Indexes")
        .and_then(FbxNode::extract_i32_array)
        .unwrap_or_default();
    let weights = node
        .child("Weights")
        .and_then(FbxNode::extract_f64_array)
        .unwrap_or_default();
    let transform = parse_fbx_mat4_child(node, "Transform");
    let transform_link = parse_fbx_mat4_child(node, "TransformLink");
    FbxCluster {
        id,
        indexes,
        weights,
        transform,
        transform_link,
    }
}

fn parse_fbx_anim_curve_node(node: &FbxNode, fallback_id: i64) -> FbxAnimCurveNode {
    let id = node
        .props
        .first()
        .and_then(FbxProp::as_i64)
        .unwrap_or(fallback_id);
    let node_name = node
        .props
        .get(1)
        .and_then(FbxProp::as_str)
        .map(clean_fbx_name)
        .unwrap_or_default();
    let is_scale = matches!(node_name.as_str(), "S" | "Lcl Scaling");
    let mut default_xyz = if is_scale { [1.0f32; 3] } else { [0.0f32; 3] };
    let mut has_default = [false; 3];
    if let Some(pb) = node
        .child("Properties70")
        .or_else(|| node.child("Properties60"))
    {
        let val_idx = if pb.name == "Properties70" { 4usize } else { 3usize };
        for p in &pb.children {
            if (p.name != "P" && p.name != "Property") || p.props.len() <= val_idx {
                continue;
            }
            if let Some(v) = p.props[val_idx].as_f64() {
                let fv = v as f32;
                if fv.is_finite() {
                    match p.props[0].as_str() {
                        Some("d|X") => {
                            default_xyz[0] = fv;
                            has_default[0] = true;
                        }
                        Some("d|Y") => {
                            default_xyz[1] = fv;
                            has_default[1] = true;
                        }
                        Some("d|Z") => {
                            default_xyz[2] = fv;
                            has_default[2] = true;
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    FbxAnimCurveNode {
        id,
        default_xyz,
        has_default,
    }
}

fn parse_fbx_anim_curve(node: &FbxNode, fallback_id: i64) -> Option<FbxAnimCurve> {
    let id = node
        .props
        .first()
        .and_then(FbxProp::as_i64)
        .unwrap_or(fallback_id);
    let key_times = node.child("KeyTime").and_then(FbxNode::extract_i64_array)?;
    let key_values = node
        .child("KeyValueFloat")
        .and_then(FbxNode::extract_f64_array)?;
    let count = key_times.len().min(key_values.len());
    if count == 0 {
        return None;
    }
    let mut times_secs = Vec::with_capacity(count);
    let mut values = Vec::with_capacity(count);
    for i in 0..count {
        let t = ((key_times[i] as f64) / FBX_TICKS_PER_SECOND) as f32;
        let v = key_values[i] as f32;
        if t.is_finite() {
            times_secs.push(t);
            values.push(if v.is_finite() { v } else { 0.0 });
        }
    }
    if times_secs.is_empty() {
        return None;
    }
    Some(FbxAnimCurve {
        id,
        times_secs,
        values,
    })
}

fn sample_anim_curve(curve: &FbxAnimCurve, t: f32) -> f32 {
    if curve.times_secs.is_empty() {
        return 0.0;
    }
    let raw = if t <= curve.times_secs[0] {
        curve.values[0]
    } else {
        let last = curve.times_secs.len() - 1;
        if t >= curve.times_secs[last] {
            curve.values[last]
        } else {
            let mut res = curve.values[last];
            for i in 0..last {
                let t0 = curve.times_secs[i];
                let t1 = curve.times_secs[i + 1];
                if t >= t0 && t <= t1 {
                    let dt = t1 - t0;
                    if dt <= 1e-8 {
                        res = curve.values[i];
                    } else {
                        let alpha = (t - t0) / dt;
                        res = curve.values[i] + (curve.values[i + 1] - curve.values[i]) * alpha;
                    }
                    break;
                }
            }
            res
        }
    };
    if raw.is_finite() { raw } else { 0.0 }
}

fn sample_layer_vec3(
    layer: &FbxLayerVec3,
    v_idx: usize,
    pv_idx: usize,
    poly_idx: usize,
    default: [f32; 3],
) -> [f32; 3] {
    let lookup = match layer.mapping {
        FbxMappingMode::ByControlPoint => v_idx,
        FbxMappingMode::ByPolygonVertex => pv_idx,
        FbxMappingMode::ByPolygon => poly_idx,
        FbxMappingMode::AllSame => 0,
    };
    let direct_idx = if let Some(idx_arr) = &layer.indices {
        idx_arr.get(lookup).copied().unwrap_or(0).max(0) as usize
    } else {
        lookup
    };
    layer.values.get(direct_idx).copied().unwrap_or(default)
}

fn sample_layer_vec2(
    layer: &FbxLayerVec2,
    v_idx: usize,
    pv_idx: usize,
    poly_idx: usize,
) -> [f32; 2] {
    let lookup = match layer.mapping {
        FbxMappingMode::ByControlPoint => v_idx,
        FbxMappingMode::ByPolygonVertex => pv_idx,
        FbxMappingMode::ByPolygon => poly_idx,
        FbxMappingMode::AllSame => 0,
    };
    let direct_idx = if let Some(idx_arr) = &layer.indices {
        idx_arr.get(lookup).copied().unwrap_or(0).max(0) as usize
    } else {
        lookup
    };
    layer.values.get(direct_idx).copied().unwrap_or([0.0, 0.0])
}

fn quantize_top4_skin_weights(influences: &[(u16, f32)]) -> ([u16; 4], [u8; 4]) {
    if influences.is_empty() {
        return ([0, 0, 0, 0], [255, 0, 0, 0]);
    }
    let mut merged: Vec<(u16, f32)> = Vec::new();
    for &(joint, weight) in influences {
        if !weight.is_finite() || weight <= 0.0 {
            continue;
        }
        if let Some(existing) = merged.iter_mut().find(|(j, _)| *j == joint) {
            existing.1 += weight;
        } else {
            merged.push((joint, weight));
        }
    }
    merged.sort_by(|a, b| b.1.total_cmp(&a.1));
    merged.truncate(4);
    let total: f32 = merged.iter().map(|(_, w)| *w).sum();
    if !total.is_finite() || total <= 1e-8 {
        return ([0, 0, 0, 0], [255, 0, 0, 0]);
    }

    let mut joints = [0u16; 4];
    let mut weights = [0u8; 4];
    let mut remainders = [(0usize, 0.0f32); 4];
    let count = merged.len();
    let mut sum: u32 = 0;

    for i in 0..count {
        joints[i] = merged[i].0;
        let scaled = (merged[i].1 / total) * 255.0;
        let floored = scaled.floor().clamp(0.0, 255.0) as u8;
        weights[i] = floored;
        sum += u32::from(floored);
        remainders[i] = (i, scaled - f32::from(floored));
    }

    if sum < 255 {
        let deficit = (255 - sum) as usize;
        let active = &mut remainders[..count];
        active.sort_by(|a, b| b.1.total_cmp(&a.1));
        for k in 0..deficit {
            let idx = active[k % count].0;
            weights[idx] = weights[idx].saturating_add(1);
        }
    } else if sum > 255 {
        let excess = (sum - 255) as usize;
        let active = &mut remainders[..count];
        active.sort_by(|a, b| a.1.total_cmp(&b.1));
        for k in 0..excess {
            let idx = active[k % count].0;
            weights[idx] = weights[idx].saturating_sub(1);
        }
    }

    (joints, weights)
}

fn infer_texture_extension(path_hint: Option<&str>, bytes: &[u8]) -> String {
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        return "png".to_string();
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return "jpg".to_string();
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return "webp".to_string();
    }
    if let Some(hint) = path_hint {
        if let Some(ext) = Path::new(hint).extension().and_then(|e| e.to_str()) {
            let clean = ext.trim().to_ascii_lowercase();
            if !clean.is_empty() {
                return clean;
            }
        }
    }
    "bin".to_string()
}

fn push_dedup_texture(
    textures: &mut Vec<ExtractedTexture>,
    hash_index: &mut HashMap<u64, Vec<usize>>,
    name: String,
    bytes: Vec<u8>,
    extension: String,
) -> usize {
    let content_hash = fnv1a_64(&bytes);
    if let Some(candidates) = hash_index.get(&content_hash) {
        for &idx in candidates {
            if textures[idx].bytes == bytes {
                return idx;
            }
        }
    }
    let idx = textures.len();
    textures.push(ExtractedTexture {
        name,
        bytes,
        extension,
        content_hash,
    });
    hash_index.entry(content_hash).or_default().push(idx);
    idx
}

fn compute_bounds(positions: &[[f32; 3]]) -> ([f32; 3], [f32; 3]) {
    if positions.is_empty() {
        return ([0.0; 3], [0.0; 3]);
    }
    let mut min_b = [f32::INFINITY; 3];
    let mut max_b = [f32::NEG_INFINITY; 3];
    for p in positions {
        for axis in 0..3 {
            if p[axis] < min_b[axis] {
                min_b[axis] = p[axis];
            }
            if p[axis] > max_b[axis] {
                max_b[axis] = p[axis];
            }
        }
    }
    (min_b, max_b)
}

fn compute_scene_root_normalization(
    bounds_min: [f32; 3],
    bounds_max: [f32; 3],
    has_bounds: bool,
) -> (f32, [f32; 3]) {
    if !has_bounds {
        return (1.0, [0.0, 0.0, 0.0]);
    }
    let extent_x = bounds_max[0] - bounds_min[0];
    let extent_y = bounds_max[1] - bounds_min[1];
    let extent_z = bounds_max[2] - bounds_min[2];
    let max_extent = extent_x.max(extent_y).max(extent_z);
    let root_scale = if max_extent > 50.0 {
        20.0 / max_extent
    } else if max_extent < 0.05 && max_extent > 1e-6 {
        1.0 / max_extent
    } else {
        1.0
    };
    let center_x = (bounds_min[0] + bounds_max[0]) * 0.5;
    let center_z = (bounds_min[2] + bounds_max[2]) * 0.5;
    let base_y = bounds_min[1];
    let root_offset = [
        -center_x * root_scale,
        -base_y * root_scale,
        -center_z * root_scale,
    ];
    (root_scale, root_offset)
}

#[derive(Default)]
struct SubMeshBucket {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 3]>,
    indices: Vec<u32>,
    control_points: Vec<usize>,
}

fn split_and_build_submeshes(
    geom: &FbxGeometry,
    base_name: &str,
    geom_mat: Mat4,
    model_materials: &[usize],
    all_materials: &[ImportedMaterial],
    skin_cp_data: Option<&[([u16; 4], [u8; 4])]>,
) -> Result<Vec<ImportedSubMesh>, String> {
    let has_normals = geom.normals.is_some();
    let has_colors = geom.colors.is_some();

    let linear3 = Mat3::from_mat4(geom_mat);
    let det = linear3.determinant();
    let flip_winding = det < 0.0;
    let normal_mat = if det.abs() > 1e-12 {
        linear3.inverse().transpose()
    } else {
        linear3
    };

    let mut buckets: BTreeMap<usize, SubMeshBucket> = BTreeMap::new();
    let mut poly: Vec<(usize, usize)> = Vec::new();
    let mut poly_idx = 0usize;
    let mut total_verts = 0usize;
    let mut total_indices = 0usize;

    for (pv_idx, &raw) in geom.polygon_vertex_indices.iter().enumerate() {
        let end_of_poly = raw < 0;
        let v_idx = if end_of_poly {
            (!raw) as usize
        } else {
            raw as usize
        };
        if v_idx >= geom.positions.len() {
            return Err("FBX PolygonVertexIndex out of bounds".to_string());
        }
        poly.push((v_idx, pv_idx));

        if end_of_poly {
            if poly.len() >= 3 {
                let mat_slot = match &geom.materials {
                    Some(mat_layer) => match mat_layer.mapping {
                        FbxMappingMode::AllSame => {
                            mat_layer.indices.first().copied().unwrap_or(0).max(0) as usize
                        }
                        FbxMappingMode::ByPolygon => {
                            mat_layer.indices.get(poly_idx).copied().unwrap_or(0).max(0) as usize
                        }
                        _ => mat_layer.indices.get(poly_idx).copied().unwrap_or(0).max(0) as usize,
                    },
                    None => 0usize,
                };

                let bucket = buckets.entry(mat_slot).or_default();
                let mut poly_out_indices = Vec::with_capacity(poly.len());

                for &(vi, pvi) in &poly {
                    total_verts += 1;
                    if total_verts > MAX_VERTICES {
                        return Err(format!(
                            "FBX triangulated vertex count exceeds limit of {MAX_VERTICES}"
                        ));
                    }
                    let out_idx = u32::try_from(bucket.positions.len())
                        .map_err(|_| "FBX geometry exceeds u32 vertex limit".to_string())?;
                    let p_raw = Vec3::from_array(geom.positions[vi]);
                    let p_xform = geom_mat.transform_point3(p_raw);
                    bucket.positions.push(p_xform.to_array());
                    bucket.control_points.push(vi);

                    if let Some(layer_n) = &geom.normals {
                        let n_raw =
                            Vec3::from_array(sample_layer_vec3(layer_n, vi, pvi, poly_idx, [0.0, 1.0, 0.0]));
                        let n_xform = normal_mat * n_raw;
                        bucket.normals.push(normalize3(n_xform.to_array()));
                    }
                    if let Some(layer_uv) = &geom.uvs {
                        bucket.uvs.push(sample_layer_vec2(layer_uv, vi, pvi, poly_idx));
                    } else {
                        bucket.uvs.push([0.0, 0.0]);
                    }
                    if let Some(layer_c) = &geom.colors {
                        bucket.colors.push(sample_layer_vec3(
                            layer_c,
                            vi,
                            pvi,
                            poly_idx,
                            [1.0, 1.0, 1.0],
                        ));
                    }
                    poly_out_indices.push(out_idx);
                }

                for k in 1..(poly_out_indices.len() - 1) {
                    total_indices += 3;
                    if total_indices > MAX_INDICES {
                        return Err(format!(
                            "FBX triangulated index count exceeds limit of {MAX_INDICES}"
                        ));
                    }
                    if flip_winding {
                        bucket.indices.push(poly_out_indices[0]);
                        bucket.indices.push(poly_out_indices[k + 1]);
                        bucket.indices.push(poly_out_indices[k]);
                    } else {
                        bucket.indices.push(poly_out_indices[0]);
                        bucket.indices.push(poly_out_indices[k]);
                        bucket.indices.push(poly_out_indices[k + 1]);
                    }
                }
            }
            poly.clear();
            poly_idx += 1;
        }
    }

    let multi_bucket = buckets.len() > 1;
    let mut out = Vec::with_capacity(buckets.len());

    for (mat_slot, mut bucket) in buckets {
        if bucket.indices.is_empty() || bucket.positions.is_empty() {
            continue;
        }
        if !has_normals {
            let mut accum: HashMap<usize, Vec3> = HashMap::new();
            for tri in bucket.indices.chunks_exact(3) {
                let i0 = tri[0] as usize;
                let i1 = tri[1] as usize;
                let i2 = tri[2] as usize;
                let p0 = Vec3::from_array(bucket.positions[i0]);
                let p1 = Vec3::from_array(bucket.positions[i1]);
                let p2 = Vec3::from_array(bucket.positions[i2]);
                let fn_vec = (p1 - p0).cross(p2 - p0);
                for &idx in &[i0, i1, i2] {
                    let cp = bucket.control_points[idx];
                    *accum.entry(cp).or_insert(Vec3::ZERO) += fn_vec;
                }
            }
            bucket.normals = bucket
                .control_points
                .iter()
                .map(|cp| {
                    let v = accum.get(cp).copied().unwrap_or(Vec3::Y);
                    normalize3(v.to_array())
                })
                .collect();
        }

        let material_index = model_materials
            .get(mat_slot)
            .copied()
            .or_else(|| model_materials.first().copied());
        let material = material_index.and_then(|idx| all_materials.get(idx).cloned());

        let (skin_joints, skin_weights, bind_positions, bind_normals) =
            if let Some(cp_skin) = skin_cp_data {
                let mut sj = Vec::with_capacity(bucket.control_points.len());
                let mut sw = Vec::with_capacity(bucket.control_points.len());
                for &cp in &bucket.control_points {
                    let (j, w) = cp_skin
                        .get(cp)
                        .copied()
                        .unwrap_or(([0, 0, 0, 0], [255, 0, 0, 0]));
                    sj.push(j);
                    sw.push(w);
                }
                let bp = bucket.positions.clone();
                let bn = bucket.normals.clone();
                (sj, sw, bp, bn)
            } else {
                (Vec::new(), Vec::new(), Vec::new(), Vec::new())
            };

        let (bounds_min, bounds_max) = compute_bounds(&bucket.positions);
        let mesh = ImportedMesh {
            positions: bucket.positions,
            normals: bucket.normals,
            uvs: bucket.uvs,
            colors: if has_colors { bucket.colors } else { Vec::new() },
            indices: bucket.indices,
            bounds_min,
            bounds_max,
            material,
            embedded_textures: Vec::new(),
            skin_joints,
            skin_weights,
            bind_positions,
            bind_normals,
        };

        let sub_name = if multi_bucket {
            format!("{base_name}_mat{mat_slot}")
        } else {
            base_name.to_string()
        };

        out.push(ImportedSubMesh {
            name: sub_name,
            mesh,
            material_index,
            pivot_offset: [0.0, 0.0, 0.0],
        });
    }

    Ok(out)
}

fn bake_fbx_rest_pose_in_skeleton_space(mesh: &mut ImportedMesh, rest_skin_mats: &[Mat4]) {
    let vert_count = mesh.positions.len();
    if vert_count == 0
        || rest_skin_mats.is_empty()
        || mesh.skin_joints.len() != vert_count
        || mesh.skin_weights.len() != vert_count
        || mesh.bind_positions.len() != vert_count
    {
        return;
    }
    let has_bind_normals = mesh.bind_normals.len() == vert_count && mesh.normals.len() == vert_count;
    for v in 0..vert_count {
        let jv = mesh.skin_joints[v];
        let wv = mesh.skin_weights[v];
        let w_sum: f32 = wv.iter().map(|&b| f32::from(b)).sum();
        if w_sum <= 0.0 {
            continue;
        }
        let inv_sum = 1.0 / w_sum;
        let mut c0 = bbe_core::Vec4::ZERO;
        let mut c1 = bbe_core::Vec4::ZERO;
        let mut c2 = bbe_core::Vec4::ZERO;
        let mut c3 = bbe_core::Vec4::ZERO;
        for k in 0..4 {
            let w = f32::from(wv[k]) * inv_sum;
            if w <= 0.0 {
                continue;
            }
            let jm = rest_skin_mats
                .get(usize::from(jv[k]))
                .copied()
                .unwrap_or(Mat4::IDENTITY);
            c0 += jm.x_axis * w;
            c1 += jm.y_axis * w;
            c2 += jm.z_axis * w;
            c3 += jm.w_axis * w;
        }
        let m_skin = Mat4::from_cols(c0, c1, c2, c3);
        let p = m_skin.transform_point3(Vec3::from_array(mesh.bind_positions[v]));
        if p.is_finite() {
            mesh.positions[v] = p.to_array();
        }
        if has_bind_normals {
            let m3 = Mat3::from_mat4(m_skin);
            let det = m3.determinant();
            let max_col = m3
                .x_axis
                .length()
                .max(m3.y_axis.length())
                .max(m3.z_axis.length());
            let (m3_norm, norm_det) = if max_col.is_finite() && max_col > 0.0 {
                let inv_s = max_col.recip();
                let mn = Mat3::from_cols(m3.x_axis * inv_s, m3.y_axis * inv_s, m3.z_axis * inv_s);
                (mn, mn.determinant())
            } else {
                (m3, 0.0)
            };
            let normal_mat = if norm_det.abs() > 1e-6 && det.abs() > 1e-24 {
                let inv_t = m3_norm.inverse().transpose();
                if inv_t.is_finite() {
                    if norm_det < 0.0 || det < 0.0 {
                        inv_t * -1.0
                    } else {
                        inv_t
                    }
                } else {
                    m3
                }
            } else {
                m3
            };
            let n = normal_mat * Vec3::from_array(mesh.bind_normals[v]);
            if n.is_finite() {
                mesh.normals[v] = normalize3(n.to_array());
            }
        }
    }
    let (bmin, bmax) = compute_bounds(&mesh.positions);
    mesh.bounds_min = bmin;
    mesh.bounds_max = bmax;
}

pub(crate) fn load_fbx_scene_bytes(
    bytes: &[u8],
    base_dir: Option<&Path>,
) -> Result<ImportedScene, String> {
    if bytes.is_empty() {
        return Err("FBX input is empty".to_string());
    }

    let nodes = if bytes.len() >= 27 && &bytes[0..21] == FBX_BINARY_MAGIC {
        parse_fbx_binary(bytes)?
    } else {
        parse_fbx_ascii(bytes)?
    };

    let global_xform = parse_global_settings_matrix(&nodes);

    let mut geometries: HashMap<i64, FbxGeometry> = HashMap::new();
    let mut geometry_order: Vec<i64> = Vec::new();
    let mut models: HashMap<i64, FbxModel> = HashMap::new();
    let mut model_order: Vec<i64> = Vec::new();
    let mut material_id_to_index: HashMap<i64, usize> = HashMap::new();
    let mut materials: Vec<ImportedMaterial> = Vec::new();
    let mut texture_defs: HashMap<i64, FbxTextureDef> = HashMap::new();
    let mut video_defs: HashMap<i64, FbxVideoDef> = HashMap::new();
    let mut skin_ids: HashSet<i64> = HashSet::new();
    let mut clusters: HashMap<i64, FbxCluster> = HashMap::new();
    let mut anim_stacks: Vec<FbxAnimStack> = Vec::new();
    let mut anim_layer_ids: HashSet<i64> = HashSet::new();
    let mut anim_curve_nodes: HashMap<i64, FbxAnimCurveNode> = HashMap::new();
    let mut anim_curves: HashMap<i64, FbxAnimCurve> = HashMap::new();

    let mut synthetic_id = -1i64;
    if let Some(objects) = nodes.iter().find(|n| n.name == "Objects") {
        for child in &objects.children {
            match child.name.as_str() {
                "Geometry" => {
                    if let Some(g) = parse_fbx_geometry_node(child, synthetic_id)? {
                        geometry_order.push(g.id);
                        geometries.insert(g.id, g);
                    }
                    synthetic_id -= 1;
                }
                "Model" => {
                    let m = parse_fbx_model_node(child, synthetic_id);
                    model_order.push(m.id);
                    models.insert(m.id, m);
                    synthetic_id -= 1;
                }
                "Material" => {
                    let (id, mat) = parse_fbx_material_node(child, synthetic_id);
                    let idx = materials.len();
                    materials.push(mat);
                    material_id_to_index.insert(id, idx);
                    synthetic_id -= 1;
                }
                "Texture" => {
                    let t = parse_fbx_texture_node(child, synthetic_id);
                    texture_defs.insert(t.id, t);
                    synthetic_id -= 1;
                }
                "Video" => {
                    let v = parse_fbx_video_node(child, synthetic_id);
                    video_defs.insert(v.id, v);
                    synthetic_id -= 1;
                }
                "Deformer" => {
                    let subclass = child
                        .props
                        .get(2)
                        .and_then(FbxProp::as_str)
                        .unwrap_or("");
                    match subclass {
                        "Skin" => {
                            let id = child
                                .props
                                .first()
                                .and_then(FbxProp::as_i64)
                                .unwrap_or(synthetic_id);
                            skin_ids.insert(id);
                        }
                        "Cluster" => {
                            let c = parse_fbx_cluster_node(child, synthetic_id);
                            clusters.insert(c.id, c);
                        }
                        _ => {}
                    }
                    synthetic_id -= 1;
                }
                "AnimationStack" => {
                    let id = child
                        .props
                        .first()
                        .and_then(FbxProp::as_i64)
                        .unwrap_or(synthetic_id);
                    let name = child
                        .props
                        .get(1)
                        .and_then(FbxProp::as_str)
                        .map(clean_fbx_name)
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| format!("Take_{id}"));
                    anim_stacks.push(FbxAnimStack { id, name });
                    synthetic_id -= 1;
                }
                "AnimationLayer" => {
                    let id = child
                        .props
                        .first()
                        .and_then(FbxProp::as_i64)
                        .unwrap_or(synthetic_id);
                    anim_layer_ids.insert(id);
                    synthetic_id -= 1;
                }
                "AnimationCurveNode" => {
                    let cn = parse_fbx_anim_curve_node(child, synthetic_id);
                    anim_curve_nodes.insert(cn.id, cn);
                    synthetic_id -= 1;
                }
                "AnimationCurve" => {
                    if let Some(curve) = parse_fbx_anim_curve(child, synthetic_id) {
                        anim_curves.insert(curve.id, curve);
                    }
                    synthetic_id -= 1;
                }
                _ => {}
            }
        }
    }

    if geometries.is_empty() {
        for node in &nodes {
            if node.name == "Geometry" {
                if let Some(g) = parse_fbx_geometry_node(node, synthetic_id)? {
                    geometry_order.push(g.id);
                    geometries.insert(g.id, g);
                }
                synthetic_id -= 1;
            }
        }
    }

    if geometries.is_empty() && models.is_empty() {
        return Err("FBX contains no Geometry or Model nodes".to_string());
    }

    let mut model_parents: HashMap<i64, i64> = HashMap::new();
    let mut model_geoms: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut geom_bound_to_model: HashSet<i64> = HashSet::new();
    let mut model_materials: HashMap<i64, Vec<usize>> = HashMap::new();
    let mut tex_to_video: HashMap<i64, i64> = HashMap::new();
    let mut mat_textures: HashMap<usize, Vec<(i64, String)>> = HashMap::new();
    let mut geom_skins: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut skin_clusters: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut cluster_bone: HashMap<i64, i64> = HashMap::new();
    let mut stack_layers: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut layer_curve_nodes: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut curve_node_target: HashMap<i64, (i64, String)> = HashMap::new();
    let mut curve_node_curves: HashMap<i64, Vec<(i64, String)>> = HashMap::new();

    if let Some(conns) = nodes.iter().find(|n| n.name == "Connections") {
        for c in &conns.children {
            if c.name != "C" && c.name != "Connect" {
                continue;
            }
            if c.props.len() < 3 {
                continue;
            }
            let conn_type = c.props[0].as_str().unwrap_or("");
            let (Some(child_id), Some(parent_id)) = (c.props[1].as_i64(), c.props[2].as_i64())
            else {
                continue;
            };
            let prop_name = c
                .props
                .get(3)
                .and_then(FbxProp::as_str)
                .unwrap_or("")
                .to_string();

            if conn_type == "OO" {
                if models.contains_key(&child_id) && models.contains_key(&parent_id) {
                    model_parents.insert(child_id, parent_id);
                } else if geometries.contains_key(&child_id) && models.contains_key(&parent_id) {
                    model_geoms.entry(parent_id).or_default().push(child_id);
                    geom_bound_to_model.insert(child_id);
                } else if let Some(&mat_idx) = material_id_to_index.get(&child_id) {
                    if models.contains_key(&parent_id) {
                        model_materials.entry(parent_id).or_default().push(mat_idx);
                    }
                } else if video_defs.contains_key(&child_id)
                    && texture_defs.contains_key(&parent_id)
                {
                    tex_to_video.insert(parent_id, child_id);
                } else if texture_defs.contains_key(&child_id) {
                    if let Some(&mat_idx) = material_id_to_index.get(&parent_id) {
                        mat_textures
                            .entry(mat_idx)
                            .or_default()
                            .push((child_id, "DiffuseColor".to_string()));
                    }
                } else if skin_ids.contains(&child_id) && geometries.contains_key(&parent_id) {
                    geom_skins.entry(parent_id).or_default().push(child_id);
                } else if clusters.contains_key(&child_id) && skin_ids.contains(&parent_id) {
                    skin_clusters.entry(parent_id).or_default().push(child_id);
                } else if models.contains_key(&child_id) && clusters.contains_key(&parent_id) {
                    cluster_bone.insert(parent_id, child_id);
                } else if anim_layer_ids.contains(&child_id) {
                    stack_layers.entry(parent_id).or_default().push(child_id);
                } else if anim_curve_nodes.contains_key(&child_id)
                    && anim_layer_ids.contains(&parent_id)
                {
                    layer_curve_nodes.entry(parent_id).or_default().push(child_id);
                }
            } else if conn_type == "OP" {
                if texture_defs.contains_key(&child_id) {
                    if let Some(&mat_idx) = material_id_to_index.get(&parent_id) {
                        mat_textures
                            .entry(mat_idx)
                            .or_default()
                            .push((child_id, prop_name));
                    }
                } else if anim_curve_nodes.contains_key(&child_id)
                    && models.contains_key(&parent_id)
                {
                    curve_node_target.insert(child_id, (parent_id, prop_name));
                } else if anim_curves.contains_key(&child_id)
                    && anim_curve_nodes.contains_key(&parent_id)
                {
                    curve_node_curves
                        .entry(parent_id)
                        .or_default()
                        .push((child_id, prop_name));
                }
            }
        }
    }

    let mut textures: Vec<ExtractedTexture> = Vec::new();
    let mut tex_hash_index: HashMap<u64, Vec<usize>> = HashMap::new();
    let mut warnings: Vec<String> = Vec::new();

    for (&mat_idx, tex_links) in &mat_textures {
        for (tex_id, prop_slot) in tex_links {
            let Some(tex_def) = texture_defs.get(tex_id) else {
                continue;
            };
            let video = tex_to_video.get(tex_id).and_then(|vid| video_defs.get(vid));
            let rel_path_opt = tex_def
                .rel_filename
                .clone()
                .or_else(|| video.and_then(|v| v.rel_filename.clone()));

            let mut resolved_tex_idx: Option<usize> = None;
            if let Some(vid) = video {
                if let Some(content) = &vid.content {
                    let ext = infer_texture_extension(rel_path_opt.as_deref(), content);
                    let tex_name = if !tex_def.name.is_empty() {
                        tex_def.name.clone()
                    } else {
                        vid.name.clone()
                    };
                    resolved_tex_idx = Some(push_dedup_texture(
                        &mut textures,
                        &mut tex_hash_index,
                        tex_name,
                        content.clone(),
                        ext,
                    ));
                }
            }

            if resolved_tex_idx.is_none() {
                if let (Some(dir), Some(rel)) = (base_dir, rel_path_opt.as_deref()) {
                    if let Some(safe_path) = safe_resolve_companion_path(dir, rel) {
                        if let Ok(meta) = std::fs::metadata(&safe_path) {
                            if meta.len() <= MAX_DECOMPRESSED_BYTES {
                                if let Ok(data) = std::fs::read(&safe_path) {
                                    let ext = infer_texture_extension(Some(rel), &data);
                                    resolved_tex_idx = Some(push_dedup_texture(
                                        &mut textures,
                                        &mut tex_hash_index,
                                        tex_def.name.clone(),
                                        data,
                                        ext,
                                    ));
                                }
                            }
                        }
                    } else {
                        warnings.push(format!(
                            "ignored unsafe companion texture path '{}'",
                            rel
                        ));
                    }
                }
            }

            let safe_rel = rel_path_opt.and_then(|rel| {
                let dummy = Path::new(".");
                safe_resolve_companion_path(dummy, &rel).map(|_| rel)
            });

            if let Some(mat) = materials.get_mut(mat_idx) {
                match prop_slot.as_str() {
                    "DiffuseColor" | "BaseColor" | "Albedo" | "" => {
                        if mat.albedo_tex_index.is_none() {
                            mat.albedo_tex_index = resolved_tex_idx;
                        }
                        if mat.albedo_rel_path.is_none() {
                            mat.albedo_rel_path = safe_rel;
                        }
                    }
                    "NormalMap" | "Bump" => {
                        if mat.normal_tex_index.is_none() {
                            mat.normal_tex_index = resolved_tex_idx;
                        }
                        if mat.normal_rel_path.is_none() {
                            mat.normal_rel_path = safe_rel;
                        }
                    }
                    "EmissiveColor" => {
                        if mat.emissive_tex_index.is_none() {
                            mat.emissive_tex_index = resolved_tex_idx;
                        }
                        if mat.emissive_rel_path.is_none() {
                            mat.emissive_rel_path = safe_rel;
                        }
                    }
                    "AmbientOcclusion" | "Occlusion" => {
                        if mat.occlusion_tex_index.is_none() {
                            mat.occlusion_tex_index = resolved_tex_idx;
                        }
                        if mat.occlusion_rel_path.is_none() {
                            mat.occlusion_rel_path = safe_rel;
                        }
                    }
                    "Roughness" | "ShininessExponent" => {
                        if mat.roughness_rel_path.is_none() {
                            mat.roughness_rel_path = safe_rel;
                        }
                    }
                    "Metallic" | "Metalness" => {
                        if mat.metallic_rel_path.is_none() {
                            mat.metallic_rel_path = safe_rel;
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    let mut model_id_to_model_idx: HashMap<i64, usize> = HashMap::new();
    for (idx, &mid) in model_order.iter().enumerate() {
        model_id_to_model_idx.insert(mid, idx);
    }

    let mut model_local_mats: Vec<Mat4> = Vec::with_capacity(model_order.len());
    for &mid in &model_order {
        let model = &models[&mid];
        let has_parent = model_parents
            .get(&mid)
            .and_then(|pid| model_id_to_model_idx.get(pid))
            .is_some();
        let local_mat = if !has_parent {
            global_xform * model.local_matrix()
        } else {
            model.local_matrix()
        };
        model_local_mats.push(local_mat);
    }

    let mut model_world_mats: Vec<Mat4> = Vec::with_capacity(model_order.len());
    for &mid in &model_order {
        let mut chain = Vec::new();
        let mut visited = HashSet::new();
        let mut curr = Some(mid);
        while let Some(cmid) = curr {
            if !visited.insert(cmid) {
                break;
            }
            if let Some(&mi) = model_id_to_model_idx.get(&cmid) {
                chain.push(mi);
            }
            curr = model_parents.get(&cmid).copied();
        }
        let mut w = Mat4::IDENTITY;
        for &mi in chain.iter().rev() {
            w *= model_local_mats[mi];
        }
        model_world_mats.push(w);
    }

    let mut bone_model_ids: Vec<i64> = Vec::new();
    let mut bone_id_set: HashSet<i64> = HashSet::new();
    for &mid in &model_order {
        if models[&mid].is_bone_kind() && bone_id_set.insert(mid) {
            bone_model_ids.push(mid);
        }
    }
    for &bone_mid in cluster_bone.values() {
        if models.contains_key(&bone_mid) && bone_id_set.insert(bone_mid) {
            bone_model_ids.push(bone_mid);
        }
    }

    let mut bone_model_to_idx: HashMap<i64, usize> = HashMap::new();
    for (b_idx, &b_mid) in bone_model_ids.iter().enumerate() {
        bone_model_to_idx.insert(b_mid, b_idx);
    }

    let mut cluster_geom_mat: HashMap<i64, Mat4> = HashMap::new();
    for (&mid, g_ids) in &model_geoms {
        let gm = models[&mid].geometric_matrix();
        for &gid in g_ids {
            if let Some(s_ids) = geom_skins.get(&gid) {
                for &sid in s_ids {
                    if let Some(c_ids) = skin_clusters.get(&sid) {
                        for &cid in c_ids {
                            cluster_geom_mat.insert(cid, gm);
                        }
                    }
                }
            }
        }
    }

    let mut bone_ibms: HashMap<i64, [f32; 16]> = HashMap::new();
    for (&cluster_id, &bone_mid) in &cluster_bone {
        if let Some(cluster) = clusters.get(&cluster_id) {
            let geom_mat = cluster_geom_mat
                .get(&cluster_id)
                .copied()
                .unwrap_or(Mat4::IDENTITY);
            let geom_inv = safe_mat4_inverse(geom_mat);
            let link_inv = safe_mat4_inverse(cluster.transform_link);
            let ibm = link_inv * cluster.transform * geom_inv;
            let ibm = if ibm.is_finite() { ibm } else { Mat4::IDENTITY };
            bone_ibms.insert(bone_mid, ibm.to_cols_array());
        }
    }

    let mut skeletons: Vec<ImportedSkeleton> = Vec::new();
    if !bone_model_ids.is_empty() {
        let mut bones = Vec::with_capacity(bone_model_ids.len());
        for &b_mid in &bone_model_ids {
            let model_idx = model_id_to_model_idx[&b_mid];
            let node_name = models[&b_mid].name.clone();
            let mut parent_bone = None;
            let mut cur = model_parents.get(&b_mid).copied();
            let mut visited = HashSet::new();
            visited.insert(b_mid);
            while let Some(pid) = cur {
                if !visited.insert(pid) {
                    break;
                }
                if let Some(&pbi) = bone_model_to_idx.get(&pid) {
                    parent_bone = Some(pbi);
                    break;
                }
                cur = model_parents.get(&pid).copied();
            }
            let bone_world = model_world_mats[model_idx];
            let local_m = if let Some(pbi) = parent_bone {
                let p_model_idx = model_id_to_model_idx[&bone_model_ids[pbi]];
                let p_world = model_world_mats[p_model_idx];
                let prod = safe_mat4_inverse(p_world) * bone_world;
                if prod.is_finite() { prod } else { bone_world }
            } else {
                bone_world
            };
            let (translation, rotation_deg, scale) = decompose_mat4_trs_yxz_deg(local_m);
            let ibm = bone_ibms.get(&b_mid).copied().unwrap_or_else(|| {
                Mat4::IDENTITY.to_cols_array()
            });
            bones.push(ImportedBone {
                name: node_name,
                node_index: model_idx,
                parent_bone,
                translation,
                rotation_deg,
                scale,
                raw_local_translation: translation,
                raw_local_rotation_deg: rotation_deg,
                raw_local_scale: scale,
                parent_prefix_matrix: Mat4::IDENTITY.to_cols_array(),
                rest_local_matrix: local_m.to_cols_array(),
                length: 0.0,
                inverse_bind_matrix: ibm,
            });
        }
        let skel_name = bones
            .iter()
            .find(|b| b.parent_bone.is_none())
            .map(|b| b.name.clone())
            .unwrap_or_else(|| "Skeleton".to_string());
        skeletons.push(ImportedSkeleton {
            name: skel_name,
            bones,
            parent_source_node: None,
        });
    }

    let mut geom_skin_cp_weights: HashMap<i64, Vec<([u16; 4], [u8; 4])>> = HashMap::new();
    for (&geom_id, s_ids) in &geom_skins {
        let Some(geom) = geometries.get(&geom_id) else {
            continue;
        };
        let mut cp_influences: Vec<Vec<(u16, f32)>> = vec![Vec::new(); geom.positions.len()];
        let mut any_cluster = false;
        for &sid in s_ids {
            let Some(c_ids) = skin_clusters.get(&sid) else {
                continue;
            };
            for &cid in c_ids {
                let Some(cluster) = clusters.get(&cid) else {
                    continue;
                };
                let Some(&bone_mid) = cluster_bone.get(&cid) else {
                    continue;
                };
                let Some(&bone_idx) = bone_model_to_idx.get(&bone_mid) else {
                    continue;
                };
                let Ok(bone_u16) = u16::try_from(bone_idx) else {
                    continue;
                };
                any_cluster = true;
                for (&cp_idx, &w) in cluster.indexes.iter().zip(cluster.weights.iter()) {
                    if cp_idx >= 0 && (cp_idx as usize) < cp_influences.len() && w.is_finite() && w > 0.0 {
                        cp_influences[cp_idx as usize].push((bone_u16, w as f32));
                    }
                }
            }
        }
        if any_cluster {
            let quantized: Vec<([u16; 4], [u8; 4])> = cp_influences
                .iter()
                .map(|infs| quantize_top4_skin_weights(infs))
                .collect();
            geom_skin_cp_weights.insert(geom_id, quantized);
        }
    }

    let rest_skin_mats: Vec<Mat4> = skeletons
        .first()
        .map(|skel| {
            skel.bones
                .iter()
                .map(|b| {
                    let bone_world = model_world_mats
                        .get(b.node_index)
                        .copied()
                        .unwrap_or(Mat4::IDENTITY);
                    let ibm = Mat4::from_cols_array(&b.inverse_bind_matrix);
                    let m = bone_world * ibm;
                    if m.is_finite() { m } else { Mat4::IDENTITY }
                })
                .collect()
        })
        .unwrap_or_default();

    let mut model_id_to_scene_node: HashMap<i64, usize> = HashMap::new();
    for &mid in &model_order {
        if !bone_id_set.contains(&mid) {
            let idx = model_id_to_scene_node.len();
            model_id_to_scene_node.insert(mid, idx);
        }
    }

    let mut scene_nodes: Vec<ImportedSceneNode> = Vec::with_capacity(model_id_to_scene_node.len());
    let mut node_local_mats: Vec<Mat4> = Vec::with_capacity(model_id_to_scene_node.len());

    for &mid in &model_order {
        if bone_id_set.contains(&mid) {
            continue;
        }
        let model = &models[&mid];
        let model_idx = model_id_to_model_idx[&mid];
        let mut parent_scene_idx: Option<usize> = None;
        let mut parent_bone_ref: Option<(i64, usize)> = None;
        let mut cur = model_parents.get(&mid).copied();
        let mut visited = HashSet::new();
        visited.insert(mid);
        while let Some(pid) = cur {
            if !visited.insert(pid) {
                break;
            }
            if let Some(&p_sidx) = model_id_to_scene_node.get(&pid) {
                parent_scene_idx = Some(p_sidx);
                break;
            }
            if !skeletons.is_empty() {
                if let Some(&b_idx) = bone_model_to_idx.get(&pid) {
                    parent_bone_ref = Some((pid, b_idx));
                    break;
                }
            }
            cur = model_parents.get(&pid).copied();
        }

        let (parent, parent_bone, local_mat) = if let Some(p_sidx) = parent_scene_idx {
            (Some(p_sidx), None, model.local_matrix())
        } else if let Some((bone_mid, b_idx)) = parent_bone_ref {
            let bone_world = model_world_mats[model_id_to_model_idx[&bone_mid]];
            let node_world = model_world_mats[model_idx];
            let prod = safe_mat4_inverse(bone_world) * node_world;
            let local_m = if prod.is_finite() { prod } else { node_world };
            (None, Some((0, b_idx)), local_m)
        } else {
            (None, None, global_xform * model.local_matrix())
        };
        let (translation, rotation_deg, scale) = decompose_mat4_trs_yxz_deg(local_mat);
        node_local_mats.push(local_mat);
        scene_nodes.push(ImportedSceneNode {
            name: model.name.clone(),
            parent,
            parent_bone,
            translation,
            rotation_deg,
            scale,
            submesh_indices: Vec::new(),
            light_index: None,
            skin_index: None,
            source_node_index: Some(model_idx),
            custom_properties: BTreeMap::new(),
        });
    }

    let emitted_node_has_children: HashSet<usize> =
        scene_nodes.iter().filter_map(|n| n.parent).collect();

    let mut submeshes: Vec<ImportedSubMesh> = Vec::new();
    for &mid in &model_order {
        let Some(g_ids) = model_geoms.get(&mid) else {
            continue;
        };
        let model = &models[&mid];
        let geom_mat = model.geometric_matrix();
        let mat_list = model_materials
            .get(&mid)
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        for &gid in g_ids {
            let Some(geom) = geometries.get(&gid) else {
                continue;
            };
            let skin_data = geom_skin_cp_weights.get(&gid).map(Vec::as_slice);
            let is_skinned = skin_data.is_some() && !skeletons.is_empty();
            let mut built = split_and_build_submeshes(
                geom,
                &model.name,
                geom_mat,
                mat_list,
                &materials,
                skin_data,
            )?;
            if let Some(&node_idx) = model_id_to_scene_node.get(&mid) {
                if is_skinned {
                    for sm in &mut built {
                        bake_fbx_rest_pose_in_skeleton_space(&mut sm.mesh, &rest_skin_mats);
                    }
                    if !emitted_node_has_children.contains(&node_idx) {
                        scene_nodes[node_idx].parent = None;
                        scene_nodes[node_idx].parent_bone = None;
                        scene_nodes[node_idx].translation = [0.0, 0.0, 0.0];
                        scene_nodes[node_idx].rotation_deg = [0.0, 0.0, 0.0];
                        scene_nodes[node_idx].scale = [1.0, 1.0, 1.0];
                        scene_nodes[node_idx].skin_index = Some(0);
                        node_local_mats[node_idx] = Mat4::IDENTITY;
                        for sm in built {
                            let sm_idx = submeshes.len();
                            submeshes.push(sm);
                            scene_nodes[node_idx].submesh_indices.push(sm_idx);
                        }
                    } else {
                        let mut sm_indices = Vec::with_capacity(built.len());
                        for sm in built {
                            let sm_idx = submeshes.len();
                            submeshes.push(sm);
                            sm_indices.push(sm_idx);
                        }
                        node_local_mats.push(Mat4::IDENTITY);
                        scene_nodes.push(ImportedSceneNode {
                            name: model.name.clone(),
                            parent: None,
                            parent_bone: None,
                            translation: [0.0, 0.0, 0.0],
                            rotation_deg: [0.0, 0.0, 0.0],
                            scale: [1.0, 1.0, 1.0],
                            submesh_indices: sm_indices,
                            light_index: None,
                            skin_index: Some(0),
                            source_node_index: None,
                            custom_properties: BTreeMap::new(),
                        });
                    }
                } else {
                    for sm in built {
                        let sm_idx = submeshes.len();
                        submeshes.push(sm);
                        scene_nodes[node_idx].submesh_indices.push(sm_idx);
                    }
                }
            } else if let Some(&bone_idx) = bone_model_to_idx.get(&mid) {
                if is_skinned {
                    for sm in &mut built {
                        bake_fbx_rest_pose_in_skeleton_space(&mut sm.mesh, &rest_skin_mats);
                    }
                }
                let mut sm_indices = Vec::with_capacity(built.len());
                for sm in built {
                    let sm_idx = submeshes.len();
                    submeshes.push(sm);
                    sm_indices.push(sm_idx);
                }
                node_local_mats.push(Mat4::IDENTITY);
                scene_nodes.push(ImportedSceneNode {
                    name: model.name.clone(),
                    parent: None,
                    parent_bone: if is_skinned { None } else { Some((0, bone_idx)) },
                    translation: [0.0, 0.0, 0.0],
                    rotation_deg: [0.0, 0.0, 0.0],
                    scale: [1.0, 1.0, 1.0],
                    submesh_indices: sm_indices,
                    light_index: None,
                    skin_index: if is_skinned { Some(0) } else { None },
                    source_node_index: None,
                    custom_properties: BTreeMap::new(),
                });
            }
        }
    }

    for &gid in &geometry_order {
        if geom_bound_to_model.contains(&gid) {
            continue;
        }
        let geom = &geometries[&gid];
        let skin_data = geom_skin_cp_weights.get(&gid).map(Vec::as_slice);
        let is_skinned = skin_data.is_some() && !skeletons.is_empty();
        let mut built = split_and_build_submeshes(
            geom,
            &geom.name,
            Mat4::IDENTITY,
            &[],
            &materials,
            skin_data,
        )?;
        if !built.is_empty() {
            if is_skinned {
                for sm in &mut built {
                    bake_fbx_rest_pose_in_skeleton_space(&mut sm.mesh, &rest_skin_mats);
                }
            }
            let (local_m, translation, rotation_deg, scale) = if is_skinned {
                (Mat4::IDENTITY, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])
            } else {
                let (t, r, s) = decompose_mat4_trs_yxz_deg(global_xform);
                (global_xform, t, r, s)
            };
            let mut sm_indices = Vec::with_capacity(built.len());
            for sm in built {
                let sm_idx = submeshes.len();
                submeshes.push(sm);
                sm_indices.push(sm_idx);
            }
            node_local_mats.push(local_m);
            scene_nodes.push(ImportedSceneNode {
                name: geom.name.clone(),
                parent: None,
                parent_bone: None,
                translation,
                rotation_deg,
                scale,
                submesh_indices: sm_indices,
                light_index: None,
                skin_index: if is_skinned { Some(0) } else { None },
                source_node_index: None,
                custom_properties: BTreeMap::new(),
            });
        }
    }

    let mut animations: Vec<ImportedAnimationClip> = Vec::new();
    let effective_stacks: Vec<(Option<i64>, String)> = if anim_stacks.is_empty() {
        if !anim_curve_nodes.is_empty() {
            vec![(None, "Default".to_string())]
        } else {
            Vec::new()
        }
    } else {
        anim_stacks
            .iter()
            .map(|s| (Some(s.id), s.name.clone()))
            .collect()
    };

    for (stack_id_opt, stack_name) in effective_stacks {
        let mut cn_ids: Vec<i64> = Vec::new();
        if let Some(sid) = stack_id_opt {
            if let Some(layers) = stack_layers.get(&sid) {
                for &lid in layers {
                    if let Some(cns) = layer_curve_nodes.get(&lid) {
                        cn_ids.extend_from_slice(cns);
                    }
                }
            }
        } else {
            cn_ids.extend(anim_curve_nodes.keys().copied());
            cn_ids.sort_unstable();
        }

        let mut channels: Vec<ImportedAnimChannel> = Vec::new();
        let mut clip_duration = 0.0f32;

        for cn_id in cn_ids {
            let Some(cn) = anim_curve_nodes.get(&cn_id) else {
                continue;
            };
            let Some((target_mid, raw_prop)) = curve_node_target.get(&cn_id) else {
                continue;
            };
            let Some(&target_model_idx) = model_id_to_model_idx.get(target_mid) else {
                continue;
            };
            let (target_node, target_name) =
                if let Some(&s_idx) = model_id_to_scene_node.get(target_mid) {
                    (s_idx, scene_nodes[s_idx].name.clone())
                } else {
                    (target_model_idx, models[target_mid].name.clone())
                };
            let property = match raw_prop.as_str() {
                "Lcl Translation" => "translation",
                "Lcl Rotation" => "rotation",
                "Lcl Scaling" => "scale",
                _ => continue,
            };

            let mut curve_x: Option<&FbxAnimCurve> = None;
            let mut curve_y: Option<&FbxAnimCurve> = None;
            let mut curve_z: Option<&FbxAnimCurve> = None;
            if let Some(linked_curves) = curve_node_curves.get(&cn_id) {
                for (cid, axis_name) in linked_curves {
                    if let Some(curve) = anim_curves.get(cid) {
                        match axis_name.as_str() {
                            "d|X" => curve_x = Some(curve),
                            "d|Y" => curve_y = Some(curve),
                            "d|Z" => curve_z = Some(curve),
                            _ => {}
                        }
                    }
                }
            }

            let mut all_times: Vec<f32> = Vec::new();
            for c_opt in [curve_x, curve_y, curve_z] {
                if let Some(c) = c_opt {
                    all_times.extend_from_slice(&c.times_secs);
                }
            }
            if all_times.is_empty() {
                continue;
            }
            all_times.sort_by(|a, b| a.total_cmp(b));
            let mut times: Vec<f32> = Vec::with_capacity(all_times.len());
            for t in all_times {
                if times.last().is_none_or(|&prev| (t - prev).abs() > 1e-6) {
                    times.push(t);
                }
            }

            let global_unit_scale = {
                let s = global_xform.x_axis.truncate().length();
                if s.is_finite() && s > 1e-12 { s } else { 1.0 }
            };
            let global_axis_mat =
                global_xform * Mat4::from_scale(Vec3::splat(global_unit_scale.recip()));
            let model = &models[target_mid];
            let is_root = model_parents
                .get(target_mid)
                .and_then(|pid| model_id_to_model_idx.get(pid))
                .is_none();
            let r_pre = fbx_euler_matrix(model.pre_rotation_deg, 0);
            let r_post_inv = safe_mat4_inverse(fbx_euler_matrix(model.post_rotation_deg, 0));
            let default_fallback = if property == "scale" { 1.0 } else { 0.0 };
            let mut values: Vec<[f32; 3]> = Vec::with_capacity(times.len());
            for &t in &times {
                let raw_x = curve_x.map(|c| sample_anim_curve(c, t)).unwrap_or(
                    if property == "scale" && !cn.has_default[0] {
                        1.0
                    } else {
                        cn.default_xyz[0]
                    },
                );
                let raw_y = curve_y.map(|c| sample_anim_curve(c, t)).unwrap_or(
                    if property == "scale" && !cn.has_default[1] {
                        1.0
                    } else {
                        cn.default_xyz[1]
                    },
                );
                let raw_z = curve_z.map(|c| sample_anim_curve(c, t)).unwrap_or(
                    if property == "scale" && !cn.has_default[2] {
                        1.0
                    } else {
                        cn.default_xyz[2]
                    },
                );
                let x = if raw_x.is_finite() { raw_x } else { default_fallback };
                let y = if raw_y.is_finite() { raw_y } else { default_fallback };
                let z = if raw_z.is_finite() { raw_z } else { default_fallback };
                if property == "rotation" {
                    let r_lcl = fbx_euler_matrix(Vec3::new(x, y, z), model.rotation_order);
                    let composed = r_pre * r_lcl * r_post_inv;
                    let final_rot = if is_root {
                        global_axis_mat * composed
                    } else {
                        composed
                    };
                    let q = safe_quat_from_mat4(&final_rot);
                    values.push(quat_to_euler_yxz_deg(q));
                } else if property == "translation" {
                    if is_root {
                        let p = global_xform.transform_point3(Vec3::new(x, y, z));
                        values.push(if p.is_finite() { p.to_array() } else { [0.0; 3] });
                    } else {
                        values.push([x, y, z]);
                    }
                } else if is_root {
                    let s = [
                        x * global_unit_scale,
                        y * global_unit_scale,
                        z * global_unit_scale,
                    ];
                    values.push(if s[0].is_finite() && s[1].is_finite() && s[2].is_finite() {
                        s
                    } else {
                        [1.0; 3]
                    });
                } else {
                    values.push([x, y, z]);
                }
            }

            let ch_dur = times.last().copied().unwrap_or(0.0).max(0.0);
            if ch_dur > clip_duration {
                clip_duration = ch_dur;
            }

            channels.push(ImportedAnimChannel {
                target_node,
                target_name,
                property: property.to_string(),
                interpolation: ImportedAnimInterpolation::Linear,
                keyframe_count: times.len(),
                duration_secs: ch_dur,
                times,
                values,
                ..Default::default()
            });
        }

        if !channels.is_empty() {
            animations.push(ImportedAnimationClip {
                name: stack_name,
                duration_secs: clip_duration,
                channels,
            });
        }
    }

    let mut world_mats: Vec<Mat4> = Vec::with_capacity(scene_nodes.len());
    for idx in 0..scene_nodes.len() {
        let mut chain = Vec::new();
        let mut visited = HashSet::new();
        let mut curr = Some(idx);
        while let Some(ci) = curr {
            if !visited.insert(ci) {
                break;
            }
            chain.push(ci);
            curr = scene_nodes[ci].parent;
        }
        let mut w = chain
            .last()
            .and_then(|&root_ci| scene_nodes[root_ci].parent_bone)
            .and_then(|(si, bi)| skeletons.get(si).and_then(|s| s.bones.get(bi)))
            .and_then(|b| model_world_mats.get(b.node_index).copied())
            .unwrap_or(Mat4::IDENTITY);
        for &ci in chain.iter().rev() {
            w *= node_local_mats[ci];
        }
        world_mats.push(w);
    }

    let mut scene_min = [f32::INFINITY; 3];
    let mut scene_max = [f32::NEG_INFINITY; 3];
    let mut has_bounds = false;
    for (node_idx, node) in scene_nodes.iter().enumerate() {
        let w = world_mats[node_idx];
        for &sm_idx in &node.submesh_indices {
            for &p in &submeshes[sm_idx].mesh.positions {
                let wp = w.transform_point3(Vec3::from_array(p)).to_array();
                has_bounds = true;
                for axis in 0..3 {
                    if wp[axis] < scene_min[axis] {
                        scene_min[axis] = wp[axis];
                    }
                    if wp[axis] > scene_max[axis] {
                        scene_max[axis] = wp[axis];
                    }
                }
            }
        }
    }

    let (bounds_min, bounds_max) = if has_bounds {
        (scene_min, scene_max)
    } else {
        ([0.0; 3], [0.0; 3])
    };
    let (root_scale, root_offset) =
        compute_scene_root_normalization(bounds_min, bounds_max, has_bounds);

    let root_name = scene_nodes
        .iter()
        .find(|n| n.parent.is_none())
        .map(|n| n.name.clone())
        .unwrap_or_else(|| "FBXScene".to_string());

    Ok(ImportedScene {
        root_name,
        nodes: scene_nodes,
        submeshes,
        materials,
        textures,
        lights: Vec::new(),
        skeletons,
        animations,
        bounds_min,
        bounds_max,
        root_scale,
        root_offset,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::ZlibEncoder;
    use std::io::Write;

    enum BinProp {
        I32(i32),
        I64(i64),
        F64(f64),
        Str(String),
        Bytes(Vec<u8>),
        F64Array(Vec<f64>, bool),
        I32Array(Vec<i32>, bool),
        I64Array(Vec<i64>, bool),
    }

    struct BinNode {
        name: String,
        props: Vec<BinProp>,
        children: Vec<BinNode>,
    }

    impl BinNode {
        fn new(name: &str, props: Vec<BinProp>, children: Vec<BinNode>) -> Self {
            Self {
                name: name.to_string(),
                props,
                children,
            }
        }
    }

    fn write_bin_prop(out: &mut Vec<u8>, prop: &BinProp) {
        match prop {
            BinProp::I32(v) => {
                out.push(b'I');
                out.extend_from_slice(&v.to_le_bytes());
            }
            BinProp::I64(v) => {
                out.push(b'L');
                out.extend_from_slice(&v.to_le_bytes());
            }
            BinProp::F64(v) => {
                out.push(b'D');
                out.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            BinProp::Str(s) => {
                out.push(b'S');
                out.extend_from_slice(&(s.len() as u32).to_le_bytes());
                out.extend_from_slice(s.as_bytes());
            }
            BinProp::Bytes(b) => {
                out.push(b'R');
                out.extend_from_slice(&(b.len() as u32).to_le_bytes());
                out.extend_from_slice(b);
            }
            BinProp::F64Array(vals, compress) => {
                out.push(b'd');
                let mut raw = Vec::with_capacity(vals.len() * 8);
                for &v in vals {
                    raw.extend_from_slice(&v.to_bits().to_le_bytes());
                }
                write_bin_array_payload(out, vals.len() as u32, &raw, *compress);
            }
            BinProp::I32Array(vals, compress) => {
                out.push(b'i');
                let mut raw = Vec::with_capacity(vals.len() * 4);
                for &v in vals {
                    raw.extend_from_slice(&v.to_le_bytes());
                }
                write_bin_array_payload(out, vals.len() as u32, &raw, *compress);
            }
            BinProp::I64Array(vals, compress) => {
                out.push(b'l');
                let mut raw = Vec::with_capacity(vals.len() * 8);
                for &v in vals {
                    raw.extend_from_slice(&v.to_le_bytes());
                }
                write_bin_array_payload(out, vals.len() as u32, &raw, *compress);
            }
        }
    }

    fn write_bin_array_payload(out: &mut Vec<u8>, count: u32, raw: &[u8], compress: bool) {
        out.extend_from_slice(&count.to_le_bytes());
        if compress {
            let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
            enc.write_all(raw).unwrap();
            let comp = enc.finish().unwrap();
            out.extend_from_slice(&1u32.to_le_bytes());
            out.extend_from_slice(&(comp.len() as u32).to_le_bytes());
            out.extend_from_slice(&comp);
        } else {
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
            out.extend_from_slice(raw);
        }
    }

    fn write_bin_node(out: &mut Vec<u8>, node: &BinNode, is_64bit: bool) {
        let mut prop_bytes = Vec::new();
        for p in &node.props {
            write_bin_prop(&mut prop_bytes, p);
        }
        let header_pos = out.len();
        let header_size = if is_64bit { 25 } else { 13 };
        out.resize(header_pos + header_size, 0);
        out.extend_from_slice(node.name.as_bytes());
        out.extend_from_slice(&prop_bytes);
        if !node.children.is_empty() {
            for ch in &node.children {
                write_bin_node(out, ch, is_64bit);
            }
            let sentinel_size = if is_64bit { 25 } else { 13 };
            out.resize(out.len() + sentinel_size, 0);
        }
        let end_offset = out.len();
        if is_64bit {
            out[header_pos..header_pos + 8].copy_from_slice(&(end_offset as u64).to_le_bytes());
            out[header_pos + 8..header_pos + 16]
                .copy_from_slice(&(node.props.len() as u64).to_le_bytes());
            out[header_pos + 16..header_pos + 24]
                .copy_from_slice(&(prop_bytes.len() as u64).to_le_bytes());
            out[header_pos + 24] = node.name.len() as u8;
        } else {
            out[header_pos..header_pos + 4].copy_from_slice(&(end_offset as u32).to_le_bytes());
            out[header_pos + 4..header_pos + 8]
                .copy_from_slice(&(node.props.len() as u32).to_le_bytes());
            out[header_pos + 8..header_pos + 12]
                .copy_from_slice(&(prop_bytes.len() as u32).to_le_bytes());
            out[header_pos + 12] = node.name.len() as u8;
        }
    }

    fn build_binary_fbx(version: u32, roots: &[BinNode]) -> Vec<u8> {
        let is_64bit = version >= 7500;
        let mut out = Vec::new();
        out.extend_from_slice(FBX_BINARY_MAGIC);
        out.extend_from_slice(&[0x1A, 0x00]);
        out.extend_from_slice(&version.to_le_bytes());
        for n in roots {
            write_bin_node(&mut out, n, is_64bit);
        }
        let sentinel_size = if is_64bit { 25 } else { 13 };
        out.resize(out.len() + sentinel_size, 0);
        out
    }

    fn p70_vec3(name: &str, v: [f64; 3]) -> BinNode {
        BinNode::new(
            "P",
            vec![
                BinProp::Str(name.to_string()),
                BinProp::Str("Vector3D".to_string()),
                BinProp::Str("Vector".to_string()),
                BinProp::Str(String::new()),
                BinProp::F64(v[0]),
                BinProp::F64(v[1]),
                BinProp::F64(v[2]),
            ],
            vec![],
        )
    }

    fn p70_f64(name: &str, v: f64) -> BinNode {
        BinNode::new(
            "P",
            vec![
                BinProp::Str(name.to_string()),
                BinProp::Str("double".to_string()),
                BinProp::Str("Number".to_string()),
                BinProp::Str(String::new()),
                BinProp::F64(v),
            ],
            vec![],
        )
    }

    fn p70_i32(name: &str, v: i32) -> BinNode {
        BinNode::new(
            "P",
            vec![
                BinProp::Str(name.to_string()),
                BinProp::Str("int".to_string()),
                BinProp::Str("Integer".to_string()),
                BinProp::Str(String::new()),
                BinProp::I32(v),
            ],
            vec![],
        )
    }

    fn conn_oo(child: i64, parent: i64) -> BinNode {
        BinNode::new(
            "C",
            vec![
                BinProp::Str("OO".to_string()),
                BinProp::I64(child),
                BinProp::I64(parent),
            ],
            vec![],
        )
    }

    fn conn_op(child: i64, parent: i64, prop: &str) -> BinNode {
        BinNode::new(
            "C",
            vec![
                BinProp::Str("OP".to_string()),
                BinProp::I64(child),
                BinProp::I64(parent),
                BinProp::Str(prop.to_string()),
            ],
            vec![],
        )
    }

    #[test]
    fn binary_7500_multinode_zlib_embedded_texture_and_material_split() {
        let png_sig = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3, 4];
        let fbx = build_binary_fbx(
            7500,
            &[
                BinNode::new(
                    "GlobalSettings",
                    vec![],
                    vec![BinNode::new(
                        "Properties70",
                        vec![],
                        vec![p70_f64("UnitScaleFactor", 100.0), p70_i32("UpAxis", 1)],
                    )],
                ),
                BinNode::new(
                    "Objects",
                    vec![],
                    vec![
                        BinNode::new(
                            "Geometry",
                            vec![
                                BinProp::I64(100),
                                BinProp::Str("QuadMesh\0\x01Geometry".to_string()),
                                BinProp::Str("Mesh".to_string()),
                            ],
                            vec![
                                BinNode::new(
                                    "Vertices",
                                    vec![BinProp::F64Array(
                                        vec![
                                            0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0,
                                            0.0,
                                        ],
                                        true,
                                    )],
                                    vec![],
                                ),
                                BinNode::new(
                                    "PolygonVertexIndex",
                                    vec![BinProp::I32Array(vec![0, 1, -3, 0, 2, -4], true)],
                                    vec![],
                                ),
                                BinNode::new(
                                    "LayerElementUV",
                                    vec![BinProp::I32(0)],
                                    vec![
                                        BinNode::new(
                                            "MappingInformationType",
                                            vec![BinProp::Str("ByControlPoint".to_string())],
                                            vec![],
                                        ),
                                        BinNode::new(
                                            "ReferenceInformationType",
                                            vec![BinProp::Str("Direct".to_string())],
                                            vec![],
                                        ),
                                        BinNode::new(
                                            "UV",
                                            vec![BinProp::F64Array(
                                                vec![0.0, 0.25, 1.0, 0.25, 1.0, 0.75, 0.0, 0.75],
                                                true,
                                            )],
                                            vec![],
                                        ),
                                    ],
                                ),
                                BinNode::new(
                                    "LayerElementMaterial",
                                    vec![BinProp::I32(0)],
                                    vec![
                                        BinNode::new(
                                            "MappingInformationType",
                                            vec![BinProp::Str("ByPolygon".to_string())],
                                            vec![],
                                        ),
                                        BinNode::new(
                                            "ReferenceInformationType",
                                            vec![BinProp::Str("IndexToDirect".to_string())],
                                            vec![],
                                        ),
                                        BinNode::new(
                                            "Materials",
                                            vec![BinProp::I32Array(vec![0, 1], false)],
                                            vec![],
                                        ),
                                    ],
                                ),
                            ],
                        ),
                        BinNode::new(
                            "Model",
                            vec![
                                BinProp::I64(200),
                                BinProp::Str("ParentMesh\0\x01Model".to_string()),
                                BinProp::Str("Mesh".to_string()),
                            ],
                            vec![BinNode::new(
                                "Properties70",
                                vec![],
                                vec![
                                    p70_vec3("Lcl Translation", [2.0, 0.0, 0.0]),
                                    p70_vec3("GeometricTranslation", [10.0, 0.0, 0.0]),
                                ],
                            )],
                        ),
                        BinNode::new(
                            "Model",
                            vec![
                                BinProp::I64(201),
                                BinProp::Str("ChildNull\0\x01Model".to_string()),
                                BinProp::Str("Null".to_string()),
                            ],
                            vec![BinNode::new(
                                "Properties70",
                                vec![],
                                vec![p70_vec3("Lcl Translation", [0.0, 3.0, 0.0])],
                            )],
                        ),
                        BinNode::new(
                            "Material",
                            vec![
                                BinProp::I64(300),
                                BinProp::Str("RedMat\0\x01Material".to_string()),
                                BinProp::Str(String::new()),
                            ],
                            vec![BinNode::new(
                                "Properties70",
                                vec![],
                                vec![
                                    p70_vec3("DiffuseColor", [1.0, 0.0, 0.0]),
                                    p70_f64("Roughness", 0.35),
                                    p70_f64("Metalness", 0.8),
                                ],
                            )],
                        ),
                        BinNode::new(
                            "Material",
                            vec![
                                BinProp::I64(301),
                                BinProp::Str("BlueMat\0\x01Material".to_string()),
                                BinProp::Str(String::new()),
                            ],
                            vec![BinNode::new(
                                "Properties70",
                                vec![],
                                vec![
                                    p70_vec3("DiffuseColor", [0.0, 0.0, 1.0]),
                                    p70_f64("Opacity", 0.5),
                                ],
                            )],
                        ),
                        BinNode::new(
                            "Texture",
                            vec![
                                BinProp::I64(400),
                                BinProp::Str("AlbedoTex\0\x01Texture".to_string()),
                                BinProp::Str(String::new()),
                            ],
                            vec![],
                        ),
                        BinNode::new(
                            "Video",
                            vec![
                                BinProp::I64(401),
                                BinProp::Str("AlbedoVid\0\x01Video".to_string()),
                                BinProp::Str("Clip".to_string()),
                            ],
                            vec![BinNode::new(
                                "Content",
                                vec![BinProp::Bytes(png_sig.clone())],
                                vec![],
                            )],
                        ),
                    ],
                ),
                BinNode::new(
                    "Connections",
                    vec![],
                    vec![
                        conn_oo(100, 200),
                        conn_oo(201, 200),
                        conn_oo(300, 200),
                        conn_oo(301, 200),
                        conn_oo(401, 400),
                        conn_op(400, 300, "DiffuseColor"),
                    ],
                ),
            ],
        );

        let scene = load_fbx_scene_bytes(&fbx, None).expect("binary 7500 FBX should parse");
        assert_eq!(scene.nodes.len(), 2);
        assert_eq!(scene.nodes[0].name, "ParentMesh");
        assert_eq!(scene.nodes[1].name, "ChildNull");
        assert_eq!(scene.nodes[1].parent, Some(0));

        assert!((scene.nodes[0].translation[0] - 2.0).abs() < 1e-4);
        assert!((scene.nodes[1].translation[0] - 0.0).abs() < 1e-4);
        assert!((scene.nodes[1].translation[1] - 3.0).abs() < 1e-4);

        assert_eq!(scene.submeshes.len(), 2);
        assert_eq!(scene.submeshes[0].material_index, Some(0));
        assert_eq!(scene.submeshes[1].material_index, Some(1));
        assert!((scene.submeshes[0].mesh.positions[0][0] - 10.0).abs() < 1e-4);
        assert!((scene.submeshes[0].mesh.uvs[0][1] - 0.75).abs() < 1e-4);

        assert_eq!(scene.textures.len(), 1);
        assert_eq!(scene.textures[0].extension, "png");
        assert_eq!(scene.textures[0].bytes, png_sig);
        assert_eq!(scene.materials[0].albedo_tex_index, Some(0));
        assert!((scene.materials[0].roughness - 0.35).abs() < 1e-4);
        assert!((scene.materials[0].metallic - 0.8).abs() < 1e-4);
        assert!((scene.materials[1].opacity - 0.5).abs() < 1e-4);
        assert_eq!(scene.materials[1].alpha_mode, 2);
    }

    #[test]
    fn rotation_order_zero_through_five_produce_distinct_expected_matrices() {
        let deg = Vec3::new(30.0, 45.0, 60.0);
        let rx = Mat4::from_rotation_x(30.0f32.to_radians());
        let ry = Mat4::from_rotation_y(45.0f32.to_radians());
        let rz = Mat4::from_rotation_z(60.0f32.to_radians());
        let expected = [
            rz * ry * rx,
            ry * rz * rx,
            rx * rz * ry,
            rz * rx * ry,
            ry * rx * rz,
            rx * ry * rz,
        ];
        for (order, exp) in expected.iter().enumerate() {
            let actual = fbx_euler_matrix(deg, order as i32);
            let a = actual.to_cols_array();
            let e = exp.to_cols_array();
            for i in 0..16 {
                assert!(
                    (a[i] - e[i]).abs() < 1e-5,
                    "order {order} mismatch at index {i}: {} vs {}",
                    a[i],
                    e[i]
                );
            }
        }
    }

    #[test]
    fn binary_7400_skinning_cluster_ibm_weights_and_animation_ticks() {
        let m_t = Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0));
        let m_tl = Mat4::from_translation(Vec3::new(4.0, 6.0, 8.0));
        let expected_ibm = m_tl.inverse() * m_t;

        let t_vals: Vec<f64> = m_t.to_cols_array().iter().map(|&x| f64::from(x)).collect();
        let tl_vals: Vec<f64> = m_tl.to_cols_array().iter().map(|&x| f64::from(x)).collect();

        let fbx = build_binary_fbx(
            7400,
            &[
                BinNode::new(
                    "GlobalSettings",
                    vec![],
                    vec![BinNode::new(
                        "Properties70",
                        vec![],
                        vec![p70_f64("UnitScaleFactor", 100.0)],
                    )],
                ),
                BinNode::new(
                    "Objects",
                    vec![],
                    vec![
                        BinNode::new(
                            "Geometry",
                            vec![
                                BinProp::I64(10),
                                BinProp::Str("SkinnedTri\0\x01Geometry".to_string()),
                                BinProp::Str("Mesh".to_string()),
                            ],
                            vec![
                                BinNode::new(
                                    "Vertices",
                                    vec![BinProp::F64Array(
                                        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
                                        false,
                                    )],
                                    vec![],
                                ),
                                BinNode::new(
                                    "PolygonVertexIndex",
                                    vec![BinProp::I32Array(vec![0, 1, -3], false)],
                                    vec![],
                                ),
                            ],
                        ),
                        BinNode::new(
                            "Model",
                            vec![
                                BinProp::I64(20),
                                BinProp::Str("MeshNode\0\x01Model".to_string()),
                                BinProp::Str("Mesh".to_string()),
                            ],
                            vec![],
                        ),
                        BinNode::new(
                            "Model",
                            vec![
                                BinProp::I64(30),
                                BinProp::Str("RootBone\0\x01Model".to_string()),
                                BinProp::Str("LimbNode".to_string()),
                            ],
                            vec![],
                        ),
                        BinNode::new(
                            "Model",
                            vec![
                                BinProp::I64(31),
                                BinProp::Str("ChildBone\0\x01Model".to_string()),
                                BinProp::Str("LimbNode".to_string()),
                            ],
                            vec![],
                        ),
                        BinNode::new(
                            "Deformer",
                            vec![
                                BinProp::I64(40),
                                BinProp::Str("Skin\0\x01Deformer".to_string()),
                                BinProp::Str("Skin".to_string()),
                            ],
                            vec![],
                        ),
                        BinNode::new(
                            "Deformer",
                            vec![
                                BinProp::I64(41),
                                BinProp::Str("ClusterRoot\0\x01SubDeformer".to_string()),
                                BinProp::Str("Cluster".to_string()),
                            ],
                            vec![
                                BinNode::new(
                                    "Indexes",
                                    vec![BinProp::I32Array(vec![0, 1], false)],
                                    vec![],
                                ),
                                BinNode::new(
                                    "Weights",
                                    vec![BinProp::F64Array(vec![0.3, 1.0], false)],
                                    vec![],
                                ),
                                BinNode::new(
                                    "Transform",
                                    vec![BinProp::F64Array(t_vals.clone(), false)],
                                    vec![],
                                ),
                                BinNode::new(
                                    "TransformLink",
                                    vec![BinProp::F64Array(tl_vals.clone(), false)],
                                    vec![],
                                ),
                            ],
                        ),
                        BinNode::new(
                            "Deformer",
                            vec![
                                BinProp::I64(42),
                                BinProp::Str("ClusterChild\0\x01SubDeformer".to_string()),
                                BinProp::Str("Cluster".to_string()),
                            ],
                            vec![
                                BinNode::new(
                                    "Indexes",
                                    vec![BinProp::I32Array(vec![0], false)],
                                    vec![],
                                ),
                                BinNode::new(
                                    "Weights",
                                    vec![BinProp::F64Array(vec![0.7], false)],
                                    vec![],
                                ),
                                BinNode::new(
                                    "Transform",
                                    vec![BinProp::F64Array(t_vals, false)],
                                    vec![],
                                ),
                                BinNode::new(
                                    "TransformLink",
                                    vec![BinProp::F64Array(tl_vals, false)],
                                    vec![],
                                ),
                            ],
                        ),
                        BinNode::new(
                            "AnimationStack",
                            vec![
                                BinProp::I64(50),
                                BinProp::Str("Walk\0\x01AnimStack".to_string()),
                                BinProp::Str(String::new()),
                            ],
                            vec![],
                        ),
                        BinNode::new(
                            "AnimationLayer",
                            vec![
                                BinProp::I64(51),
                                BinProp::Str("BaseLayer\0\x01AnimLayer".to_string()),
                                BinProp::Str(String::new()),
                            ],
                            vec![],
                        ),
                        BinNode::new(
                            "AnimationCurveNode",
                            vec![
                                BinProp::I64(52),
                                BinProp::Str("T\0\x01AnimCurveNode".to_string()),
                                BinProp::Str(String::new()),
                            ],
                            vec![BinNode::new(
                                "Properties70",
                                vec![],
                                vec![
                                    p70_f64("d|X", 0.0),
                                    p70_f64("d|Y", 5.0),
                                    p70_f64("d|Z", 0.0),
                                ],
                            )],
                        ),
                        BinNode::new(
                            "AnimationCurve",
                            vec![
                                BinProp::I64(53),
                                BinProp::Str("\0\x01AnimCurve".to_string()),
                                BinProp::Str(String::new()),
                            ],
                            vec![
                                BinNode::new(
                                    "KeyTime",
                                    vec![BinProp::I64Array(
                                        vec![0, 46_186_158_000, 92_372_316_000],
                                        true,
                                    )],
                                    vec![],
                                ),
                                BinNode::new(
                                    "KeyValueFloat",
                                    vec![BinProp::F64Array(vec![0.0, 2.5, 5.0], false)],
                                    vec![],
                                ),
                            ],
                        ),
                    ],
                ),
                BinNode::new(
                    "Connections",
                    vec![],
                    vec![
                        conn_oo(10, 20),
                        conn_oo(31, 30),
                        conn_oo(40, 10),
                        conn_oo(41, 40),
                        conn_oo(42, 40),
                        conn_oo(30, 41),
                        conn_oo(31, 42),
                        conn_oo(51, 50),
                        conn_oo(52, 51),
                        conn_op(52, 30, "Lcl Translation"),
                        conn_op(53, 52, "d|X"),
                    ],
                ),
            ],
        );

        let scene = load_fbx_scene_bytes(&fbx, None).expect("binary 7400 skinned FBX should parse");
        assert_eq!(scene.skeletons.len(), 1);
        let skel = &scene.skeletons[0];
        assert_eq!(skel.bones.len(), 2);
        assert_eq!(skel.bones[0].name, "RootBone");
        assert_eq!(skel.bones[0].parent_bone, None);
        assert_eq!(skel.bones[1].name, "ChildBone");
        assert_eq!(skel.bones[1].parent_bone, Some(0));

        let exp_arr = expected_ibm.to_cols_array();
        for i in 0..16 {
            assert!((skel.bones[0].inverse_bind_matrix[i] - exp_arr[i]).abs() < 1e-5);
        }

        let mesh = &scene.submeshes[0].mesh;
        assert_eq!(mesh.skin_joints.len(), 3);
        assert_eq!(mesh.skin_weights.len(), 3);
        assert_eq!(mesh.bind_positions.len(), 3);
        assert_eq!(mesh.bind_normals.len(), 3);
        for w in &mesh.skin_weights {
            let total: u32 = w.iter().map(|&b| u32::from(b)).sum();
            assert_eq!(total, 255);
        }
        assert_eq!(mesh.skin_joints[0][0], 1);
        assert_eq!(mesh.skin_joints[0][1], 0);
        assert_eq!(mesh.skin_weights[2], [255, 0, 0, 0]);

        assert_eq!(scene.animations.len(), 1);
        let clip = &scene.animations[0];
        assert_eq!(clip.name, "Walk");
        assert!((clip.duration_secs - 2.0).abs() < 1e-4);
        assert_eq!(clip.channels.len(), 1);
        let ch = &clip.channels[0];
        assert_eq!(ch.property, "translation");
        assert_eq!(ch.keyframe_count, 3);
        assert!((ch.times[1] - 1.0).abs() < 1e-5);
        assert!((ch.times[2] - 2.0).abs() < 1e-5);
        assert!((ch.values[1][0] - 2.5).abs() < 1e-5);
        assert!((ch.values[1][1] - 5.0).abs() < 1e-5);
    }

    #[test]
    fn ascii_fbx_z_up_and_multinode_hierarchy() {
        let ascii = r#"
; FBX 7.4.0 project file
GlobalSettings: {
    Properties70: {
        P: "UpAxis", "int", "Integer", "", 2
        P: "UpAxisSign", "int", "Integer", "", 1
        P: "UnitScaleFactor", "double", "Number", "", 100.0
    }
}
Objects: {
    Geometry: 1001, "Geometry::Tri", "Mesh" {
        Vertices: *9 {
            a: 0,0,0, 1,0,0, 0,0,1
        }
        PolygonVertexIndex: *3 {
            a: 0, 1, -3
        }
    }
    Model: 2001, "Model::Root", "Mesh" {
        Properties70: {
            P: "Lcl Translation", "Lcl Translation", "", "A", 0.0, 0.0, 2.0
        }
    }
    Model: 2002, "Model::Child", "Null" {
        Properties70: {
            P: "Lcl Translation", "Lcl Translation", "", "A", 1.0, 0.0, 0.0
        }
    }
}
Connections: {
    C: "OO", 1001, 2001
    C: "OO", 2002, 2001
}
"#;
        let scene = load_fbx_scene_bytes(ascii.as_bytes(), None).expect("ASCII FBX should parse");
        assert_eq!(scene.nodes.len(), 2);
        assert_eq!(scene.nodes[0].name, "Root");
        assert_eq!(scene.nodes[1].name, "Child");
        assert_eq!(scene.nodes[1].parent, Some(0));
        assert!((scene.nodes[0].translation[1] - 2.0).abs() < 1e-4);
        assert!(scene.nodes[0].translation[2].abs() < 1e-4);
        assert_eq!(scene.submeshes.len(), 1);
        assert_eq!(scene.submeshes[0].mesh.indices.len(), 3);
    }

    #[test]
    fn singular_cluster_matrix_falls_back_without_panic() {
        let id_vals: Vec<f64> = Mat4::IDENTITY
            .to_cols_array()
            .into_iter()
            .map(f64::from)
            .collect();
        let singular_vals = vec![0.0f64; 16];
        let fbx = build_binary_fbx(
            7400,
            &[
                BinNode::new(
                    "Objects",
                    vec![],
                    vec![
                        BinNode::new(
                            "Geometry",
                            vec![
                                BinProp::I64(10),
                                BinProp::Str("Tri\0\x01Geometry".to_string()),
                                BinProp::Str("Mesh".to_string()),
                            ],
                            vec![
                                BinNode::new(
                                    "Vertices",
                                    vec![BinProp::F64Array(
                                        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
                                        false,
                                    )],
                                    vec![],
                                ),
                                BinNode::new(
                                    "PolygonVertexIndex",
                                    vec![BinProp::I32Array(vec![0, 1, -3], false)],
                                    vec![],
                                ),
                            ],
                        ),
                        BinNode::new(
                            "Model",
                            vec![
                                BinProp::I64(20),
                                BinProp::Str("MeshNode\0\x01Model".to_string()),
                                BinProp::Str("Mesh".to_string()),
                            ],
                            vec![],
                        ),
                        BinNode::new(
                            "Model",
                            vec![
                                BinProp::I64(30),
                                BinProp::Str("RootBone\0\x01Model".to_string()),
                                BinProp::Str("LimbNode".to_string()),
                            ],
                            vec![],
                        ),
                        BinNode::new(
                            "Deformer",
                            vec![
                                BinProp::I64(40),
                                BinProp::Str("Skin\0\x01Deformer".to_string()),
                                BinProp::Str("Skin".to_string()),
                            ],
                            vec![],
                        ),
                        BinNode::new(
                            "Deformer",
                            vec![
                                BinProp::I64(41),
                                BinProp::Str("ClusterSingular\0\x01SubDeformer".to_string()),
                                BinProp::Str("Cluster".to_string()),
                            ],
                            vec![
                                BinNode::new(
                                    "Indexes",
                                    vec![BinProp::I32Array(vec![0, 1, 2], false)],
                                    vec![],
                                ),
                                BinNode::new(
                                    "Weights",
                                    vec![BinProp::F64Array(vec![1.0, 1.0, 1.0], false)],
                                    vec![],
                                ),
                                BinNode::new(
                                    "Transform",
                                    vec![BinProp::F64Array(id_vals, false)],
                                    vec![],
                                ),
                                BinNode::new(
                                    "TransformLink",
                                    vec![BinProp::F64Array(singular_vals, false)],
                                    vec![],
                                ),
                            ],
                        ),
                    ],
                ),
                BinNode::new(
                    "Connections",
                    vec![],
                    vec![
                        conn_oo(10, 20),
                        conn_oo(40, 10),
                        conn_oo(41, 40),
                        conn_oo(30, 41),
                    ],
                ),
            ],
        );

        let scene = load_fbx_scene_bytes(&fbx, None).expect("singular cluster FBX should parse");
        assert_eq!(scene.skeletons.len(), 1);
        let ibm = scene.skeletons[0].bones[0].inverse_bind_matrix;
        assert!(ibm.iter().all(|v| v.is_finite()));
        assert_eq!(ibm, Mat4::IDENTITY.to_cols_array());
    }

    #[test]
    fn non_finite_animation_keyframes_are_sanitized() {
        let fbx = build_binary_fbx(
            7400,
            &[
                BinNode::new(
                    "GlobalSettings",
                    vec![],
                    vec![BinNode::new(
                        "Properties70",
                        vec![],
                        vec![p70_f64("UnitScaleFactor", 100.0)],
                    )],
                ),
                BinNode::new(
                    "Objects",
                    vec![],
                    vec![
                        BinNode::new(
                            "Model",
                            vec![
                                BinProp::I64(30),
                                BinProp::Str("BoneA\0\x01Model".to_string()),
                                BinProp::Str("LimbNode".to_string()),
                            ],
                            vec![],
                        ),
                        BinNode::new(
                            "AnimationStack",
                            vec![
                                BinProp::I64(50),
                                BinProp::Str("Clip\0\x01AnimStack".to_string()),
                                BinProp::Str(String::new()),
                            ],
                            vec![],
                        ),
                        BinNode::new(
                            "AnimationLayer",
                            vec![
                                BinProp::I64(51),
                                BinProp::Str("Base\0\x01AnimLayer".to_string()),
                                BinProp::Str(String::new()),
                            ],
                            vec![],
                        ),
                        BinNode::new(
                            "AnimationCurveNode",
                            vec![
                                BinProp::I64(52),
                                BinProp::Str("R\0\x01AnimCurveNode".to_string()),
                                BinProp::Str(String::new()),
                            ],
                            vec![],
                        ),
                        BinNode::new(
                            "AnimationCurve",
                            vec![
                                BinProp::I64(53),
                                BinProp::Str("\0\x01AnimCurve".to_string()),
                                BinProp::Str(String::new()),
                            ],
                            vec![
                                BinNode::new(
                                    "KeyTime",
                                    vec![BinProp::I64Array(
                                        vec![0, 46_186_158_000, 92_372_316_000],
                                        false,
                                    )],
                                    vec![],
                                ),
                                BinNode::new(
                                    "KeyValueFloat",
                                    vec![BinProp::F64Array(
                                        vec![f64::NAN, f64::INFINITY, 90.0],
                                        false,
                                    )],
                                    vec![],
                                ),
                            ],
                        ),
                    ],
                ),
                BinNode::new(
                    "Connections",
                    vec![],
                    vec![
                        conn_oo(51, 50),
                        conn_oo(52, 51),
                        conn_op(52, 30, "Lcl Rotation"),
                        conn_op(53, 52, "d|Y"),
                    ],
                ),
            ],
        );

        let scene = load_fbx_scene_bytes(&fbx, None).expect("non-finite keyframe FBX should parse");
        assert_eq!(scene.animations.len(), 1);
        let ch = &scene.animations[0].channels[0];
        assert_eq!(ch.property, "rotation");
        assert_eq!(ch.values.len(), 3);
        for v in &ch.values {
            assert!(v[0].is_finite() && v[1].is_finite() && v[2].is_finite());
        }
        assert!((ch.values[2][1] - 90.0).abs() < 1e-3);
    }

    #[test]
    fn negative_y_up_axis_rotates_180_degrees() {
        let ascii = r#"
; FBX 7.4.0 project file
GlobalSettings: {
    Properties70: {
        P: "UpAxis", "int", "Integer", "", 1
        P: "UpAxisSign", "int", "Integer", "", -1
        P: "UnitScaleFactor", "double", "Number", "", 100.0
    }
}
Objects: {
    Model: 2001, "Model::Root", "Null" {
        Properties70: {
            P: "Lcl Translation", "Lcl Translation", "", "A", 0.0, -3.0, 0.0
        }
    }
}
"#;
        let scene = load_fbx_scene_bytes(ascii.as_bytes(), None).expect("ASCII -Y up FBX should parse");
        assert_eq!(scene.nodes.len(), 1);
        assert!(scene.nodes[0].translation[0].abs() < 1e-4);
        assert!((scene.nodes[0].translation[1] - 3.0).abs() < 1e-4);
        assert!(scene.nodes[0].translation[2].abs() < 1e-4);
    }

    #[test]
    fn scale_channel_defaults_unanimated_axes_to_one() {
        let fbx = build_binary_fbx(
            7400,
            &[
                BinNode::new(
                    "GlobalSettings",
                    vec![],
                    vec![BinNode::new(
                        "Properties70",
                        vec![],
                        vec![p70_f64("UnitScaleFactor", 100.0)],
                    )],
                ),
                BinNode::new(
                    "Objects",
                    vec![],
                    vec![
                        BinNode::new(
                            "Model",
                            vec![
                                BinProp::I64(30),
                                BinProp::Str("BoneScale\0\x01Model".to_string()),
                                BinProp::Str("LimbNode".to_string()),
                            ],
                            vec![],
                        ),
                        BinNode::new(
                            "AnimationStack",
                            vec![
                                BinProp::I64(50),
                                BinProp::Str("ScaleClip\0\x01AnimStack".to_string()),
                                BinProp::Str(String::new()),
                            ],
                            vec![],
                        ),
                        BinNode::new(
                            "AnimationLayer",
                            vec![
                                BinProp::I64(51),
                                BinProp::Str("Base\0\x01AnimLayer".to_string()),
                                BinProp::Str(String::new()),
                            ],
                            vec![],
                        ),
                        BinNode::new(
                            "AnimationCurveNode",
                            vec![
                                BinProp::I64(52),
                                BinProp::Str("S\0\x01AnimCurveNode".to_string()),
                                BinProp::Str(String::new()),
                            ],
                            vec![],
                        ),
                        BinNode::new(
                            "AnimationCurve",
                            vec![
                                BinProp::I64(53),
                                BinProp::Str("\0\x01AnimCurve".to_string()),
                                BinProp::Str(String::new()),
                            ],
                            vec![
                                BinNode::new(
                                    "KeyTime",
                                    vec![BinProp::I64Array(vec![0, 46_186_158_000], false)],
                                    vec![],
                                ),
                                BinNode::new(
                                    "KeyValueFloat",
                                    vec![BinProp::F64Array(vec![2.0, 3.0], false)],
                                    vec![],
                                ),
                            ],
                        ),
                    ],
                ),
                BinNode::new(
                    "Connections",
                    vec![],
                    vec![
                        conn_oo(51, 50),
                        conn_oo(52, 51),
                        conn_op(52, 30, "Lcl Scaling"),
                        conn_op(53, 52, "d|X"),
                    ],
                ),
            ],
        );

        let scene = load_fbx_scene_bytes(&fbx, None).expect("scale channel FBX should parse");
        assert_eq!(scene.animations.len(), 1);
        let ch = &scene.animations[0].channels[0];
        assert_eq!(ch.property, "scale");
        assert_eq!(ch.values.len(), 2);
        assert!((ch.values[0][0] - 2.0).abs() < 1e-5);
        assert!((ch.values[0][1] - 1.0).abs() < 1e-5);
        assert!((ch.values[0][2] - 1.0).abs() < 1e-5);
        assert!((ch.values[1][0] - 3.0).abs() < 1e-5);
        assert!((ch.values[1][1] - 1.0).abs() < 1e-5);
        assert!((ch.values[1][2] - 1.0).abs() < 1e-5);
    }

    #[test]
    fn skinned_fbx_with_centimeter_global_scale_and_null_armature_preserves_rest_pose() {
        let m_t = Mat4::IDENTITY;
        let m_tl = Mat4::from_translation(Vec3::new(0.0, 100.0, 0.0));
        let t_vals: Vec<f64> = m_t.to_cols_array().iter().map(|&x| f64::from(x)).collect();
        let tl_vals: Vec<f64> = m_tl.to_cols_array().iter().map(|&x| f64::from(x)).collect();

        let fbx = build_binary_fbx(
            7400,
            &[
                BinNode::new(
                    "GlobalSettings",
                    vec![],
                    vec![BinNode::new(
                        "Properties70",
                        vec![],
                        vec![p70_f64("UnitScaleFactor", 1.0)],
                    )],
                ),
                BinNode::new(
                    "Objects",
                    vec![],
                    vec![
                        BinNode::new(
                            "Geometry",
                            vec![
                                BinProp::I64(10),
                                BinProp::Str("SkinnedMeshGeom\x00\x01Geometry".to_string()),
                                BinProp::Str("Mesh".to_string()),
                            ],
                            vec![
                                BinNode::new(
                                    "Vertices",
                                    vec![BinProp::F64Array(
                                        vec![
                                            0.0, 100.0, 0.0,
                                            100.0, 100.0, 0.0,
                                            0.0, 200.0, 0.0,
                                        ],
                                        false,
                                    )],
                                    vec![],
                                ),
                                BinNode::new(
                                    "PolygonVertexIndex",
                                    vec![BinProp::I32Array(vec![0, 1, -3], false)],
                                    vec![],
                                ),
                            ],
                        ),
                        BinNode::new(
                            "Model",
                            vec![
                                BinProp::I64(15),
                                BinProp::Str("Armature\x00\x01Model".to_string()),
                                BinProp::Str("Null".to_string()),
                            ],
                            vec![BinNode::new(
                                "Properties70",
                                vec![],
                                vec![p70_vec3("Lcl Translation", [0.0, 50.0, 0.0])],
                            )],
                        ),
                        BinNode::new(
                            "Model",
                            vec![
                                BinProp::I64(20),
                                BinProp::Str("HeroMesh\x00\x01Model".to_string()),
                                BinProp::Str("Mesh".to_string()),
                            ],
                            vec![BinNode::new(
                                "Properties70",
                                vec![],
                                vec![p70_vec3("GeometricTranslation", [10.0, 0.0, 0.0])],
                            )],
                        ),
                        BinNode::new(
                            "Model",
                            vec![
                                BinProp::I64(30),
                                BinProp::Str("RootBone\x00\x01Model".to_string()),
                                BinProp::Str("LimbNode".to_string()),
                            ],
                            vec![BinNode::new(
                                "Properties70",
                                vec![],
                                vec![p70_vec3("Lcl Translation", [0.0, 50.0, 0.0])],
                            )],
                        ),
                        BinNode::new(
                            "Model",
                            vec![
                                BinProp::I64(31),
                                BinProp::Str("ChildBone\x00\x01Model".to_string()),
                                BinProp::Str("LimbNode".to_string()),
                            ],
                            vec![BinNode::new(
                                "Properties70",
                                vec![],
                                vec![p70_vec3("Lcl Translation", [0.0, 100.0, 0.0])],
                            )],
                        ),
                        BinNode::new(
                            "Deformer",
                            vec![
                                BinProp::I64(40),
                                BinProp::Str("Skin\x00\x01Deformer".to_string()),
                                BinProp::Str("Skin".to_string()),
                            ],
                            vec![],
                        ),
                        BinNode::new(
                            "Deformer",
                            vec![
                                BinProp::I64(41),
                                BinProp::Str("ClusterRoot\x00\x01SubDeformer".to_string()),
                                BinProp::Str("Cluster".to_string()),
                            ],
                            vec![
                                BinNode::new(
                                    "Indexes",
                                    vec![BinProp::I32Array(vec![0, 1, 2], false)],
                                    vec![],
                                ),
                                BinNode::new(
                                    "Weights",
                                    vec![BinProp::F64Array(vec![1.0, 1.0, 1.0], false)],
                                    vec![],
                                ),
                                BinNode::new(
                                    "Transform",
                                    vec![BinProp::F64Array(t_vals, false)],
                                    vec![],
                                ),
                                BinNode::new(
                                    "TransformLink",
                                    vec![BinProp::F64Array(tl_vals, false)],
                                    vec![],
                                ),
                            ],
                        ),
                    ],
                ),
                BinNode::new(
                    "Connections",
                    vec![],
                    vec![
                        conn_oo(10, 20),
                        conn_oo(20, 15),
                        conn_oo(30, 15),
                        conn_oo(31, 30),
                        conn_oo(40, 10),
                        conn_oo(41, 40),
                        conn_oo(30, 41),
                    ],
                ),
            ],
        );

        let scene = load_fbx_scene_bytes(&fbx, None)
            .expect("centimeter skinned FBX with Null armature should parse");
        assert_eq!(scene.skeletons.len(), 1);
        let skel = &scene.skeletons[0];
        assert_eq!(skel.bones.len(), 2);

        let root_bone = &skel.bones[0];
        assert_eq!(root_bone.parent_bone, None);
        assert!((Vec3::from_array(root_bone.translation) - Vec3::new(0.0, 1.0, 0.0)).length() < 1e-4);
        assert!((Vec3::from_array(root_bone.scale) - Vec3::splat(0.01)).length() < 1e-5);

        let child_bone = &skel.bones[1];
        assert_eq!(child_bone.parent_bone, Some(0));
        assert!((Vec3::from_array(child_bone.translation) - Vec3::new(0.0, 100.0, 0.0)).length() < 1e-3);
        assert!((Vec3::from_array(child_bone.scale) - Vec3::ONE).length() < 1e-4);

        let mesh_node = scene.nodes.iter().find(|n| n.name == "HeroMesh").unwrap();
        assert_eq!(mesh_node.parent, None);
        assert_eq!(mesh_node.translation, [0.0, 0.0, 0.0]);
        assert_eq!(mesh_node.rotation_deg, [0.0, 0.0, 0.0]);
        assert_eq!(mesh_node.scale, [1.0, 1.0, 1.0]);
        assert_eq!(mesh_node.skin_index, Some(0));

        let bone0_mat = Mat4::from_scale_rotation_translation(
            Vec3::from_array(root_bone.scale),
            Quat::IDENTITY,
            Vec3::from_array(root_bone.translation),
        );
        let ibm0 = Mat4::from_cols_array(&root_bone.inverse_bind_matrix);
        let skin0 = bone0_mat * ibm0;

        let sub = &scene.submeshes[mesh_node.submesh_indices[0]].mesh;
        let expected = [
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(0.0, 2.0, 0.0),
        ];
        for (i, &exp) in expected.iter().enumerate() {
            let gpu_rest = skin0.transform_point3(Vec3::from_array(sub.bind_positions[i]));
            assert!((gpu_rest - exp).length() < 1e-4);
            assert!((Vec3::from_array(sub.positions[i]) - exp).length() < 1e-4);
        }
        assert!(scene.nodes.iter().all(|n| n.name != "RootBone" && n.name != "ChildBone"));
    }

    #[test]
    fn rigid_fbx_mesh_parented_to_bone_sets_parent_bone_and_skips_bone_scene_nodes() {
        let fbx = build_binary_fbx(
            7400,
            &[
                BinNode::new(
                    "GlobalSettings",
                    vec![],
                    vec![BinNode::new(
                        "Properties70",
                        vec![],
                        vec![p70_f64("UnitScaleFactor", 100.0)],
                    )],
                ),
                BinNode::new(
                    "Objects",
                    vec![],
                    vec![
                        BinNode::new(
                            "Geometry",
                            vec![
                                BinProp::I64(10),
                                BinProp::Str("BatGeom\x00\x01Geometry".to_string()),
                                BinProp::Str("Mesh".to_string()),
                            ],
                            vec![
                                BinNode::new(
                                    "Vertices",
                                    vec![BinProp::F64Array(
                                        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
                                        false,
                                    )],
                                    vec![],
                                ),
                                BinNode::new(
                                    "PolygonVertexIndex",
                                    vec![BinProp::I32Array(vec![0, 1, -3], false)],
                                    vec![],
                                ),
                            ],
                        ),
                        BinNode::new(
                            "Model",
                            vec![
                                BinProp::I64(30),
                                BinProp::Str("RootBone\x00\x01Model".to_string()),
                                BinProp::Str("LimbNode".to_string()),
                            ],
                            vec![BinNode::new(
                                "Properties70",
                                vec![],
                                vec![p70_vec3("Lcl Translation", [0.0, 1.0, 0.0])],
                            )],
                        ),
                        BinNode::new(
                            "Model",
                            vec![
                                BinProp::I64(31),
                                BinProp::Str("HandBone\x00\x01Model".to_string()),
                                BinProp::Str("LimbNode".to_string()),
                            ],
                            vec![BinNode::new(
                                "Properties70",
                                vec![],
                                vec![p70_vec3("Lcl Translation", [0.5, 0.0, 0.0])],
                            )],
                        ),
                        BinNode::new(
                            "Model",
                            vec![
                                BinProp::I64(20),
                                BinProp::Str("BatProp\x00\x01Model".to_string()),
                                BinProp::Str("Mesh".to_string()),
                            ],
                            vec![BinNode::new(
                                "Properties70",
                                vec![],
                                vec![p70_vec3("Lcl Translation", [0.25, 0.0, 0.0])],
                            )],
                        ),
                    ],
                ),
                BinNode::new(
                    "Connections",
                    vec![],
                    vec![
                        conn_oo(31, 30),
                        conn_oo(20, 31),
                        conn_oo(10, 20),
                    ],
                ),
            ],
        );

        let scene = load_fbx_scene_bytes(&fbx, None)
            .expect("rigid FBX prop parented to bone should parse");
        assert_eq!(scene.skeletons.len(), 1);
        assert_eq!(scene.skeletons[0].bones.len(), 2);
        assert!(scene.nodes.iter().all(|n| n.name != "RootBone" && n.name != "HandBone"));
        let bat = scene.nodes.iter().find(|n| n.name == "BatProp").unwrap();
        assert_eq!(bat.parent, None);
        assert_eq!(bat.parent_bone, Some((0, 1)));
        assert_eq!(bat.skin_index, None);
        assert!((Vec3::from_array(bat.translation) - Vec3::new(0.25, 0.0, 0.0)).length() < 1e-4);
    }
}
