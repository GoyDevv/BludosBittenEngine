use crate::ast::{BinOp, Expr, ExprKind, FnDecl, Item, Program, Stmt, StmtKind, TypeAnn, UnaryOp};
use crate::span::{Diagnostic, Span};
use std::collections::HashMap;

#[derive(Clone, Eq, PartialEq, Debug)]
pub enum Ty {
    I32,
    F64,
    Bool,
    Str,
    Vec2,
    Vec3,
    Color,
    Void,
    Nil,
    List(Box<Ty>),
    Map,
    Struct(String),
    Enum(String),
}

impl Ty {
    pub fn from_ann(ann: &TypeAnn) -> Self {
        match ann {
            TypeAnn::I32 => Ty::I32,
            TypeAnn::F64 => Ty::F64,
            TypeAnn::Bool => Ty::Bool,
            TypeAnn::Str => Ty::Str,
            TypeAnn::Vec2 => Ty::Vec2,
            TypeAnn::Vec3 => Ty::Vec3,
            TypeAnn::Color => Ty::Color,
            TypeAnn::Void | TypeAnn::Inferred => Ty::Void,
            TypeAnn::List(inner) => Ty::List(Box::new(Ty::from_ann(inner))),
            TypeAnn::Map => Ty::Map,
            TypeAnn::Named(n) => Ty::Struct(n.clone()),
        }
    }
}

#[derive(Clone, Debug)]
pub struct FnSig {
    pub params: Vec<Ty>,
    pub ret: Ty,
}

#[derive(Clone, Debug)]
pub struct TypedInfo {
    pub fn_sigs: HashMap<String, FnSig>,
    pub expr_types: HashMap<(u32, u32), Ty>,
    pub globals: HashMap<String, (Ty, bool)>,
    pub enums: HashMap<String, HashMap<String, i32>>,
    pub structs: HashMap<String, Vec<(String, Ty)>>,
}

pub fn check(program: &Program) -> Result<TypedInfo, Vec<Diagnostic>> {
    let mut checker = Checker {
        fn_sigs: HashMap::new(),
        structs: HashMap::new(),
        struct_order: HashMap::new(),
        methods: HashMap::new(),
        enums: HashMap::new(),
        globals: HashMap::new(),
        scopes: Vec::new(),
        expr_types: HashMap::new(),
        diags: Vec::new(),
        loop_depth: 0,
        current_ret: Ty::Void,
        inferring_ret: false,
        inferred_ret: None,
        current_shape: None,
        shape_parents: HashMap::new(),
    };

    checker.fn_sigs.insert(
        "sqrt".into(),
        FnSig {
            params: vec![Ty::F64],
            ret: Ty::F64,
        },
    );
    checker.fn_sigs.insert(
        "abs".into(),
        FnSig {
            params: vec![Ty::F64],
            ret: Ty::F64,
        },
    );
    checker.fn_sigs.insert(
        "vec3_dot".into(),
        FnSig {
            params: vec![Ty::Vec3, Ty::Vec3],
            ret: Ty::F64,
        },
    );
    checker.fn_sigs.insert(
        "list_len".into(),
        FnSig {
            params: vec![Ty::List(Box::new(Ty::F64))],
            ret: Ty::I32,
        },
    );
    checker.fn_sigs.insert(
        "list_push".into(),
        FnSig {
            params: vec![Ty::List(Box::new(Ty::F64)), Ty::F64],
            ret: Ty::Void,
        },
    );
    checker.fn_sigs.insert(
        "list_pop".into(),
        FnSig {
            params: vec![Ty::List(Box::new(Ty::F64))],
            ret: Ty::F64,
        },
    );
    checker.fn_sigs.insert(
        "str_len".into(),
        FnSig {
            params: vec![Ty::Str],
            ret: Ty::I32,
        },
    );
    checker.fn_sigs.insert(
        "str_concat".into(),
        FnSig {
            params: vec![Ty::Str, Ty::Str],
            ret: Ty::Str,
        },
    );
    checker.fn_sigs.insert("sin".into(), FnSig { params: vec![Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("cos".into(), FnSig { params: vec![Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("move".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("set_pos".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("rotate".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("set_rot".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("set_scale".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("get_pos_x".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_pos_y".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_pos_z".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("set_time".into(), FnSig { params: vec![Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("log".into(), FnSig { params: vec![Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("play_sound".into(), FnSig { params: vec![Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("input_x".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("input_y".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("is_pressed".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("set_ui_value".into(), FnSig { params: vec![Ty::I32, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("set_ui_progress".into(), FnSig { params: vec![Ty::I32, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("set_velocity".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("apply_impulse".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("emit_particles".into(), FnSig { params: vec![Ty::I32, Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("load_scene".into(), FnSig { params: vec![Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("set_visible".into(), FnSig { params: vec![Ty::I32, Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("elapsed".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("rand".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("play_anim".into(), FnSig { params: vec![Ty::I32, Ty::Str, Ty::Bool], ret: Ty::Void });
    checker.fn_sigs.insert("stop_anim".into(), FnSig { params: vec![Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("set_anim_speed".into(), FnSig { params: vec![Ty::I32, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("tan".into(), FnSig { params: vec![Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("atan2".into(), FnSig { params: vec![Ty::F64, Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("asin".into(), FnSig { params: vec![Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("acos".into(), FnSig { params: vec![Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("floor".into(), FnSig { params: vec![Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("ceil".into(), FnSig { params: vec![Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("round".into(), FnSig { params: vec![Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("min".into(), FnSig { params: vec![Ty::F64, Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("max".into(), FnSig { params: vec![Ty::F64, Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("clamp".into(), FnSig { params: vec![Ty::F64, Ty::F64, Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("lerp".into(), FnSig { params: vec![Ty::F64, Ty::F64, Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("pow".into(), FnSig { params: vec![Ty::F64, Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("deg_to_rad".into(), FnSig { params: vec![Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("rad_to_deg".into(), FnSig { params: vec![Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("sign".into(), FnSig { params: vec![Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("move_and_slide".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("is_on_floor".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("is_on_wall".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("is_on_ceiling".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("apply_force".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("apply_torque".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("set_angular_velocity".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("get_vel_x".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_vel_y".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_vel_z".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("raycast_dist".into(), FnSig { params: vec![Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("raycast_node".into(), FnSig { params: vec![Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64], ret: Ty::I32 });
    checker.fn_sigs.insert("spherecast_dist".into(), FnSig { params: vec![Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("get_rot_x".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_rot_y".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_rot_z".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_forward_x".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_forward_y".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_forward_z".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_right_x".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_right_y".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_right_z".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("find_node".into(), FnSig { params: vec![Ty::Str], ret: Ty::I32 });
    checker.fn_sigs.insert("get_parent".into(), FnSig { params: vec![Ty::I32], ret: Ty::I32 });
    checker.fn_sigs.insert("set_active_camera".into(), FnSig { params: vec![Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("get_joystick_x".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_joystick_y".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("is_button_pressed".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("set_ui_text".into(), FnSig { params: vec![Ty::I32, Ty::Str], ret: Ty::Void });
    checker.fn_sigs.insert("set_ui_color".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("set_ui_pos".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("log_text".into(), FnSig { params: vec![Ty::Str], ret: Ty::Void });
    checker.fn_sigs.insert("get_self_id".into(), FnSig { params: vec![], ret: Ty::I32 });
    checker.fn_sigs.insert("set_var".into(), FnSig { params: vec![Ty::Str, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("get_var".into(), FnSig { params: vec![Ty::Str], ret: Ty::F64 });
    checker.fn_sigs.insert("get_up_x".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_up_y".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_up_z".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_scale_x".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_scale_y".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_scale_z".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("dist_3d".into(), FnSig { params: vec![Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("look_at".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("is_button_clicked".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("set_fov".into(), FnSig { params: vec![Ty::I32, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("nav_move_to".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("nav_stop".into(), FnSig { params: vec![Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("nav_remaining".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("physics_explosion".into(), FnSig { params: vec![Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("joint_set_motor".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("hotel_generate".into(), FnSig { params: vec![Ty::I32, Ty::I32, Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("coop_place_prop".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("coop_snap_photo".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("quality_set_preset".into(), FnSig { params: vec![Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("set_light_enabled".into(), FnSig { params: vec![Ty::I32, Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("set_light_intensity".into(), FnSig { params: vec![Ty::I32, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("set_light_color".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("set_light_range".into(), FnSig { params: vec![Ty::I32, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("restart_scene".into(), FnSig { params: vec![], ret: Ty::Void });
    checker.fn_sigs.insert("stop_sound".into(), FnSig { params: vec![Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("play_sound_3d".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("grab_prop".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("update_held_prop".into(), FnSig { params: vec![Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("release_prop".into(), FnSig { params: vec![Ty::F64, Ty::F64, Ty::F64, Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("ai_register".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("ai_notify_sound".into(), FnSig { params: vec![Ty::F64, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("ai_set_peek".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("ai_get_state".into(), FnSig { params: vec![Ty::I32], ret: Ty::I32 });
    checker.fn_sigs.insert("is_action_down".into(), FnSig { params: vec![Ty::Str], ret: Ty::F64 });
    checker.fn_sigs.insert("is_action_just_pressed".into(), FnSig { params: vec![Ty::Str], ret: Ty::F64 });
    checker.fn_sigs.insert("action_strength".into(), FnSig { params: vec![Ty::Str], ret: Ty::F64 });
    checker.fn_sigs.insert("is_key_down".into(), FnSig { params: vec![Ty::Str], ret: Ty::F64 });
    checker.fn_sigs.insert("is_key_just_pressed".into(), FnSig { params: vec![Ty::Str], ret: Ty::F64 });
    checker.fn_sigs.insert("nav_add_link".into(), FnSig { params: vec![Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("save_var".into(), FnSig { params: vec![Ty::Str, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("load_var".into(), FnSig { params: vec![Ty::Str, Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("has_save_var".into(), FnSig { params: vec![Ty::Str], ret: Ty::F64 });
    checker.fn_sigs.insert("delete_save_var".into(), FnSig { params: vec![Ty::Str], ret: Ty::Void });
    checker.fn_sigs.insert("save_str".into(), FnSig { params: vec![Ty::Str, Ty::Str], ret: Ty::Void });
    checker.fn_sigs.insert("load_str".into(), FnSig { params: vec![Ty::Str, Ty::Str], ret: Ty::Str });
    checker.fn_sigs.insert("tween_pos".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("tween_rot".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("tween_scale".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("stop_tweens".into(), FnSig { params: vec![Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("anim_create".into(), FnSig { params: vec![Ty::Str], ret: Ty::Void });
    checker.fn_sigs.insert("anim_add_key_pos".into(), FnSig { params: vec![Ty::Str, Ty::F64, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("anim_add_key_rot".into(), FnSig { params: vec![Ty::Str, Ty::F64, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("anim_add_key_scale".into(), FnSig { params: vec![Ty::Str, Ty::F64, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("anim_play_scripted".into(), FnSig { params: vec![Ty::I32, Ty::Str, Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("spawn_primitive".into(), FnSig { params: vec![Ty::Str, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64], ret: Ty::I32 });
    checker.fn_sigs.insert("clone_node".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64], ret: Ty::I32 });
    checker.fn_sigs.insert("destroy_node".into(), FnSig { params: vec![Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("set_parent".into(), FnSig { params: vec![Ty::I32, Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("get_child_count".into(), FnSig { params: vec![Ty::I32], ret: Ty::I32 });
    checker.fn_sigs.insert("get_child".into(), FnSig { params: vec![Ty::I32, Ty::I32], ret: Ty::I32 });
    checker.fn_sigs.insert("set_material_color".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("set_material_pbr".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("set_emissive".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("set_fog".into(), FnSig { params: vec![Ty::I32, Ty::F64, Ty::F64, Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("set_postfx_param".into(), FnSig { params: vec![Ty::I32, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("set_sky_exposure".into(), FnSig { params: vec![Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("to_str".into(), FnSig { params: vec![Ty::F64], ret: Ty::Str });
    checker.fn_sigs.insert("str_contains".into(), FnSig { params: vec![Ty::Str, Ty::Str], ret: Ty::F64 });
    checker.fn_sigs.insert("rand_range".into(), FnSig { params: vec![Ty::F64, Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("timer_set".into(), FnSig { params: vec![Ty::Str, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("timer_left".into(), FnSig { params: vec![Ty::Str], ret: Ty::F64 });
    checker.fn_sigs.insert("timer_done".into(), FnSig { params: vec![Ty::Str], ret: Ty::F64 });
    checker.fn_sigs.insert("emit_signal".into(), FnSig { params: vec![Ty::Str, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("has_signal".into(), FnSig { params: vec![Ty::Str], ret: Ty::F64 });
    checker.fn_sigs.insert("get_signal".into(), FnSig { params: vec![Ty::Str], ret: Ty::F64 });
    checker.fn_sigs.insert("camera_shake".into(), FnSig { params: vec![Ty::F64, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("vibrate".into(), FnSig { params: vec![Ty::I32, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("get_dt".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("get_ui_progress".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_ui_checked".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("set_ui_checked".into(), FnSig { params: vec![Ty::I32, Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("play_ui_anim".into(), FnSig { params: vec![Ty::I32, Ty::Str], ret: Ty::Void });
    checker.fn_sigs.insert("stop_ui_anim".into(), FnSig { params: vec![Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("set_gi_enabled".into(), FnSig { params: vec![Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("get_gi_enabled".into(), FnSig { params: vec![], ret: Ty::I32 });
    checker.fn_sigs.insert("set_gi_preset".into(), FnSig { params: vec![Ty::Str], ret: Ty::Void });
    checker.fn_sigs.insert("set_gi_intensity".into(), FnSig { params: vec![Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("get_gi_intensity".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("set_gi_bounce".into(), FnSig { params: vec![Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("get_gi_bounce".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("set_gi_multi_bounce".into(), FnSig { params: vec![Ty::I32], ret: Ty::Void });
    checker.fn_sigs.insert("get_gi_multi_bounce".into(), FnSig { params: vec![], ret: Ty::I32 });
    checker.fn_sigs.insert("set_gi_sky".into(), FnSig { params: vec![Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("get_gi_sky".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("set_gi_sun_bounce".into(), FnSig { params: vec![Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("get_gi_sun_bounce".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("set_gi_ground".into(), FnSig { params: vec![Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("get_gi_ground".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("set_gi_albedo".into(), FnSig { params: vec![Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("get_gi_albedo".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("set_gi_ambient".into(), FnSig { params: vec![Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("get_gi_ambient".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("set_gi_range".into(), FnSig { params: vec![Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("get_gi_range".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("wait".into(), FnSig { params: vec![Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("mouse_x".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("mouse_y".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("mouse_dx".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("mouse_dy".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("is_mouse_down".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("is_mouse_just_pressed".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("gamepad_axis_x".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("gamepad_axis_y".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("is_gamepad_pressed".into(), FnSig { params: vec![Ty::Str], ret: Ty::F64 });
    checker.fn_sigs.insert("gamepad_connected".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("touch_count".into(), FnSig { params: vec![], ret: Ty::I32 });
    checker.fn_sigs.insert("touch_x".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("touch_y".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("touch_down".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("touch_just_pressed".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("overlap_sphere_count".into(), FnSig { params: vec![Ty::F64, Ty::F64, Ty::F64, Ty::F64], ret: Ty::I32 });
    checker.fn_sigs.insert("overlap_sphere_node".into(), FnSig { params: vec![Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::I32], ret: Ty::I32 });
    checker.fn_sigs.insert("overlap_box_count".into(), FnSig { params: vec![Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64], ret: Ty::I32 });
    checker.fn_sigs.insert("overlap_box_node".into(), FnSig { params: vec![Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::F64, Ty::I32], ret: Ty::I32 });
    checker.fn_sigs.insert("project_get_num".into(), FnSig { params: vec![Ty::Str], ret: Ty::F64 });
    checker.fn_sigs.insert("project_get_text".into(), FnSig { params: vec![Ty::Str], ret: Ty::Str });
    checker.fn_sigs.insert("project_set_num".into(), FnSig { params: vec![Ty::Str, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("project_set_text".into(), FnSig { params: vec![Ty::Str, Ty::Str], ret: Ty::Void });
    checker.fn_sigs.insert("set_bus_volume".into(), FnSig { params: vec![Ty::Str, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("get_bus_volume".into(), FnSig { params: vec![Ty::Str], ret: Ty::F64 });
    checker.fn_sigs.insert("set_node_audio_volume".into(), FnSig { params: vec![Ty::I32, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("get_fov".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_visible".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_light_intensity".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("vec3_len".into(), FnSig { params: vec![Ty::Vec3], ret: Ty::F64 });
    checker.fn_sigs.insert("load_scene_name".into(), FnSig { params: vec![Ty::Str], ret: Ty::Void });
    checker.fn_sigs.insert("instance_scene".into(), FnSig { params: vec![Ty::Str, Ty::F64, Ty::F64, Ty::F64], ret: Ty::I32 });
    checker.fn_sigs.insert("rand_int".into(), FnSig { params: vec![Ty::I32, Ty::I32], ret: Ty::I32 });
    checker.fn_sigs.insert("map_len".into(), FnSig { params: vec![Ty::Map], ret: Ty::I32 });
    checker.fn_sigs.insert("map_keys".into(), FnSig { params: vec![Ty::Map], ret: Ty::List(Box::new(Ty::Str)) });
    checker.fn_sigs.insert("map".into(), FnSig { params: vec![], ret: Ty::Map });
    checker.fn_sigs.insert("get_prop_num".into(), FnSig { params: vec![Ty::I32, Ty::Str], ret: Ty::F64 });
    checker.fn_sigs.insert("set_prop_num".into(), FnSig { params: vec![Ty::I32, Ty::Str, Ty::F64], ret: Ty::Void });
    checker.fn_sigs.insert("get_prop_text".into(), FnSig { params: vec![Ty::I32, Ty::Str], ret: Ty::Str });
    checker.fn_sigs.insert("set_prop_text".into(), FnSig { params: vec![Ty::I32, Ty::Str, Ty::Str], ret: Ty::Void });
    checker.fn_sigs.insert("create_node".into(), FnSig { params: vec![Ty::Str, Ty::Str], ret: Ty::I32 });
    checker.fn_sigs.insert("user_data_path".into(), FnSig { params: vec![], ret: Ty::Str });
    checker.fn_sigs.insert("get_material_metallic".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_material_roughness".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_light_range".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_light_enabled".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_audio_volume".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("get_anim_playing".into(), FnSig { params: vec![Ty::I32], ret: Ty::F64 });
    checker.fn_sigs.insert("connect_signal".into(), FnSig { params: vec![Ty::Str, Ty::Str], ret: Ty::Void });
    checker.fn_sigs.insert("file_write".into(), FnSig { params: vec![Ty::Str, Ty::Str], ret: Ty::I32 });
    checker.fn_sigs.insert("file_append".into(), FnSig { params: vec![Ty::Str, Ty::Str], ret: Ty::I32 });
    checker.fn_sigs.insert("file_read".into(), FnSig { params: vec![Ty::Str], ret: Ty::Str });
    checker.fn_sigs.insert("file_exists".into(), FnSig { params: vec![Ty::Str], ret: Ty::I32 });
    checker.fn_sigs.insert("file_delete".into(), FnSig { params: vec![Ty::Str], ret: Ty::I32 });
    checker.fn_sigs.insert("dir_create".into(), FnSig { params: vec![Ty::Str], ret: Ty::I32 });
    checker.fn_sigs.insert("dir_list".into(), FnSig { params: vec![Ty::Str], ret: Ty::Str });
    checker.fn_sigs.insert("node_exists".into(), FnSig { params: vec![Ty::I32], ret: Ty::I32 });
    checker.fn_sigs.insert("get_node_name".into(), FnSig { params: vec![Ty::I32], ret: Ty::Str });
    checker.fn_sigs.insert("find_child".into(), FnSig { params: vec![Ty::I32, Ty::Str], ret: Ty::I32 });
    checker.fn_sigs.insert("add_tag".into(), FnSig { params: vec![Ty::I32, Ty::Str], ret: Ty::Void });
    checker.fn_sigs.insert("remove_tag".into(), FnSig { params: vec![Ty::I32, Ty::Str], ret: Ty::Void });
    checker.fn_sigs.insert("has_tag".into(), FnSig { params: vec![Ty::I32, Ty::Str], ret: Ty::I32 });
    checker.fn_sigs.insert("get_tag_count".into(), FnSig { params: vec![Ty::Str], ret: Ty::I32 });
    checker.fn_sigs.insert("get_node_by_tag".into(), FnSig { params: vec![Ty::Str, Ty::I32], ret: Ty::I32 });
    checker.fn_sigs.insert("has_prop".into(), FnSig { params: vec![Ty::I32, Ty::Str], ret: Ty::I32 });
    checker.fn_sigs.insert("call_node".into(), FnSig { params: vec![Ty::I32, Ty::Str], ret: Ty::Void });
    checker.fn_sigs.insert("str_split".into(), FnSig { params: vec![Ty::Str, Ty::Str], ret: Ty::List(Box::new(Ty::Str)) });
    checker.fn_sigs.insert("str_trim".into(), FnSig { params: vec![Ty::Str], ret: Ty::Str });
    checker.fn_sigs.insert("str_replace".into(), FnSig { params: vec![Ty::Str, Ty::Str, Ty::Str], ret: Ty::Str });
    checker.fn_sigs.insert("str_lower".into(), FnSig { params: vec![Ty::Str], ret: Ty::Str });
    checker.fn_sigs.insert("str_upper".into(), FnSig { params: vec![Ty::Str], ret: Ty::Str });
    checker.fn_sigs.insert("str_starts_with".into(), FnSig { params: vec![Ty::Str, Ty::Str], ret: Ty::I32 });
    checker.fn_sigs.insert("str_ends_with".into(), FnSig { params: vec![Ty::Str, Ty::Str], ret: Ty::I32 });
    checker.fn_sigs.insert("str_sub".into(), FnSig { params: vec![Ty::Str, Ty::I32, Ty::I32], ret: Ty::Str });
    checker.fn_sigs.insert("str_index_of".into(), FnSig { params: vec![Ty::Str, Ty::Str], ret: Ty::I32 });
    checker.fn_sigs.insert("str_join".into(), FnSig { params: vec![Ty::List(Box::new(Ty::Str)), Ty::Str], ret: Ty::Str });
    checker.fn_sigs.insert("parse_num".into(), FnSig { params: vec![Ty::Str], ret: Ty::F64 });
    checker.fn_sigs.insert("parse_int".into(), FnSig { params: vec![Ty::Str], ret: Ty::I32 });
    checker.fn_sigs.insert("int_to_str".into(), FnSig { params: vec![Ty::I32], ret: Ty::Str });
    checker.fn_sigs.insert("map_remove".into(), FnSig { params: vec![Ty::Map, Ty::Str], ret: Ty::I32 });
    checker.fn_sigs.insert("map_clear".into(), FnSig { params: vec![Ty::Map], ret: Ty::Void });
    checker.fn_sigs.insert("lerp_angle".into(), FnSig { params: vec![Ty::F64, Ty::F64, Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("move_toward".into(), FnSig { params: vec![Ty::F64, Ty::F64, Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("smoothstep".into(), FnSig { params: vec![Ty::F64, Ty::F64, Ty::F64], ret: Ty::F64 });
    checker.fn_sigs.insert("unix_time".into(), FnSig { params: vec![], ret: Ty::F64 });
    for api in crate::fields::FIELD_APIS {
        let sig = match api.kind {
            crate::fields::FieldApiKind::GetNum => FnSig {
                params: vec![Ty::I32],
                ret: Ty::F64,
            },
            crate::fields::FieldApiKind::SetNum => FnSig {
                params: vec![Ty::I32, Ty::F64],
                ret: Ty::Void,
            },
            crate::fields::FieldApiKind::GetText => FnSig {
                params: vec![Ty::I32],
                ret: Ty::Str,
            },
            crate::fields::FieldApiKind::SetText => FnSig {
                params: vec![Ty::I32, Ty::Str],
                ret: Ty::Void,
            },
        };
        checker.fn_sigs.insert(api.name.into(), sig);
    }

    let mut raw_structs = HashMap::new();
    for item in &program.items {
        if let Item::Struct(s) = item {
            raw_structs.insert(s.name.clone(), s);
            if let Some(parent) = &s.parent {
                checker.shape_parents.insert(s.name.clone(), parent.clone());
            }
        }
    }
    for item in &program.items {
        if let Item::Struct(s) = item {
            let mut order = Vec::new();
            let mut seen = std::collections::HashSet::new();
            let mut cursor = Some(s.name.clone());
            let mut chain = Vec::new();
            while let Some(name) = cursor {
                if !seen.insert(name.clone()) {
                    checker.diags.push(Diagnostic::error(
                        s.span,
                        format!("cyclic shape inheritance involving `{name}`"),
                    ));
                    break;
                }
                let Some(decl) = raw_structs.get(&name) else {
                    checker.diags.push(Diagnostic::error(
                        s.span,
                        format!("unknown parent shape `{name}`"),
                    ));
                    break;
                };
                chain.push(*decl);
                cursor = decl.parent.clone();
            }
            chain.reverse();
            let mut fields = HashMap::new();
            for decl in &chain {
                for f in &decl.fields {
                    let ty = Ty::from_ann(&f.ty);
                    fields.insert(f.name.clone(), ty.clone());
                    if let Some(pos) = order.iter().position(|(n, _)| n == &f.name) {
                        order[pos] = (f.name.clone(), ty);
                    } else {
                        order.push((f.name.clone(), ty));
                    }
                }
            }
            checker.structs.insert(s.name.clone(), fields);
            checker.struct_order.insert(s.name.clone(), order.clone());
            let params = order.iter().map(|(_, t)| t.clone()).collect();
            checker.fn_sigs.insert(
                s.name.clone(),
                FnSig {
                    params,
                    ret: Ty::Struct(s.name.clone()),
                },
            );
            for decl in &chain {
                for m in &decl.methods {
                    let mut params = vec![Ty::Struct(s.name.clone())];
                    params.extend(m.params.iter().map(|p| Ty::from_ann(&p.ty)));
                    checker.fn_sigs.insert(
                        format!("{}.{}", s.name, m.name),
                        FnSig {
                            params,
                            ret: Ty::from_ann(&m.ret),
                        },
                    );
                    checker
                        .methods
                        .insert((s.name.clone(), m.name.clone()), Ty::from_ann(&m.ret));
                }
            }
        }
    }
    checker.fn_sigs.insert("get_mouse_dx".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("get_mouse_dy".into(), FnSig { params: vec![], ret: Ty::F64 });

    for item in &program.items {
        match item {
            Item::Struct(_) => {}
            Item::Enum(e) => {
                let mut variants = HashMap::new();
                for (name, value) in &e.variants {
                    variants.insert(name.clone(), *value);
                    checker.globals.insert(format!("{}.{}", e.name, name), (Ty::I32, false));
                    checker.globals.insert(name.clone(), (Ty::I32, false));
                }
                checker.enums.insert(e.name.clone(), variants);
            }
            Item::Global(g) => {
                let ty = g
                    .ty
                    .as_ref()
                    .map(Ty::from_ann)
                    .unwrap_or(Ty::F64);
                checker.globals.insert(g.name.clone(), (ty, g.mutable));
            }
            Item::Fn(f) => {
                let params = f.params.iter().map(|p| Ty::from_ann(&p.ty)).collect();
                let ret = Ty::from_ann(&f.ret);
                if checker
                    .fn_sigs
                    .insert(f.name.clone(), FnSig { params, ret })
                    .is_some()
                {
                    checker.diags.push(Diagnostic::error(
                        f.span,
                        format!("duplicate function `{}`", f.name),
                    ));
                }
            }
        }
    }

    for item in &program.items {
        if let Item::Struct(s) = item {
            for m in &s.methods {
                let mut method = m.clone();
                method.params.insert(
                    0,
                    crate::ast::Param {
                        name: "self".into(),
                        ty: TypeAnn::Named(s.name.clone()),
                        span: m.span,
                    },
                );
                method.name = format!("{}.{}", s.name, m.name);
                checker.current_shape = Some(s.name.clone());
                checker.check_fn(&method);
                checker.current_shape = None;
            }
        }
    }
    for item in &program.items {
        if let Item::Struct(s) = item {
            for m in &s.methods {
                if let Some(sig) = checker.fn_sigs.get(&format!("{}.{}", s.name, m.name)).cloned() {
                    for other in &program.items {
                        if let Item::Struct(child) = other {
                            let key = format!("{}.{}", child.name, m.name);
                            if child.name != s.name
                                && !child.methods.iter().any(|cm| cm.name == m.name)
                            {
                                checker.fn_sigs.insert(key, sig.clone());
                            }
                        }
                    }
                }
            }
        }
    }

    for item in &program.items {
        if let Item::Global(g) = item {
            checker.push_scope();
            let init_ty = checker.check_expr(&g.init);
            checker.pop_scope();
            let final_ty = if let Some(ann) = &g.ty {
                let expected = Ty::from_ann(ann);
                if init_ty != expected && !(expected == Ty::F64 && init_ty == Ty::I32) {
                    checker.diags.push(Diagnostic::error(
                        g.init.span,
                        format!("type mismatch: expected {:?}, found {:?}", expected, init_ty),
                    ));
                }
                expected
            } else {
                init_ty
            };
            checker.globals.insert(g.name.clone(), (final_ty, g.mutable));
        }
        if let Item::Fn(f) = item {
            checker.check_fn(f);
        }
    }

    if checker.diags.is_empty() {
        Ok(TypedInfo {
            fn_sigs: checker.fn_sigs,
            expr_types: checker.expr_types,
            globals: checker.globals,
            enums: checker.enums,
            structs: checker.struct_order,
        })
    } else {
        Err(checker.diags)
    }
}

struct Binding {
    ty: Ty,
    mutable: bool,
}

struct Checker {
    fn_sigs: HashMap<String, FnSig>,
    structs: HashMap<String, HashMap<String, Ty>>,
    struct_order: HashMap<String, Vec<(String, Ty)>>,
    methods: HashMap<(String, String), Ty>,
    enums: HashMap<String, HashMap<String, i32>>,
    globals: HashMap<String, (Ty, bool)>,
    scopes: Vec<HashMap<String, Binding>>,
    expr_types: HashMap<(u32, u32), Ty>,
    diags: Vec<Diagnostic>,
    loop_depth: usize,
    current_ret: Ty,
    inferring_ret: bool,
    inferred_ret: Option<Ty>,
    current_shape: Option<String>,
    shape_parents: HashMap<String, String>,
}

impl Checker {
    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn define(&mut self, name: String, ty: Ty, mutable: bool) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name, Binding { ty, mutable });
        }
    }

    fn lookup(&self, name: &str) -> Option<Binding> {
        for scope in self.scopes.iter().rev() {
            if let Some(b) = scope.get(name) {
                return Some(Binding {
                    ty: b.ty.clone(),
                    mutable: b.mutable,
                });
            }
        }
        self.globals.get(name).map(|(ty, mutable)| Binding {
            ty: ty.clone(),
            mutable: *mutable,
        })
    }

    fn check_fn(&mut self, f: &FnDecl) {
        self.inferring_ret = f.ret == TypeAnn::Inferred;
        self.inferred_ret = None;
        self.current_ret = Ty::from_ann(&f.ret);
        self.push_scope();
        for p in &f.params {
            self.define(p.name.clone(), Ty::from_ann(&p.ty), true);
        }
        for stmt in &f.body {
            self.check_stmt(stmt);
        }
        self.pop_scope();
        if self.inferring_ret {
            let resolved = self.inferred_ret.take().unwrap_or(Ty::Void);
            if let Some(sig) = self.fn_sigs.get_mut(&f.name) {
                sig.ret = resolved;
            }
        }
        self.inferring_ret = false;
    }

    fn check_stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Let {
                name,
                mutable,
                ty,
                init,
            } => {
                let init_ty = self.check_expr(init);
                let final_ty = if let Some(ann) = ty {
                    let expected = Ty::from_ann(ann);
                    if init_ty != expected {
                        self.diags.push(Diagnostic::error(
                            init.span,
                            format!("type mismatch: expected {:?}, found {:?}", expected, init_ty),
                        ));
                    }
                    expected
                } else {
                    init_ty
                };
                self.define(name.clone(), final_ty, *mutable);
            }
            StmtKind::Assign { target, value } => {
                let val_ty = self.check_expr(value);
                match &target.kind {
                    ExprKind::Ident(name) => {
                        if let Some(b) = self.lookup(name) {
                            if !b.mutable {
                                self.diags.push(
                                    Diagnostic::error(
                                        target.span,
                                        format!("cannot change locked constant `{}`", name),
                                    )
                                    .with_help("use `bite` instead of `lock` if this value should change"),
                                );
                            } else if b.ty != val_ty {
                                self.diags.push(Diagnostic::error(
                                    value.span,
                                    format!(
                                        "type mismatch in assignment: expected {:?}, found {:?}",
                                        b.ty, val_ty
                                    ),
                                ));
                            }
                        } else {
                            self.diags.push(Diagnostic::error(
                                target.span,
                                format!("undefined variable `{}`", name),
                            ));
                        }
                    }
                    ExprKind::Field { object, field } => {
                        let ot = self.check_expr(object);
                        match ot {
                            Ty::Struct(ref sname) => {
                                if let Some(expected) =
                                    self.structs.get(sname).and_then(|fs| fs.get(field).cloned())
                                {
                                    if expected != val_ty {
                                        self.diags.push(Diagnostic::error(
                                            value.span,
                                            format!(
                                                "type mismatch in field assignment: expected {:?}, found {:?}",
                                                expected, val_ty
                                            ),
                                        ));
                                    }
                                } else {
                                    self.diags.push(Diagnostic::error(
                                        target.span,
                                        format!("unknown field `{}` on `{}`", field, sname),
                                    ));
                                }
                            }
                            _ => {
                                self.diags.push(Diagnostic::error(
                                    target.span,
                                    "field assignment requires a shape instance",
                                ));
                            }
                        }
                    }
                    ExprKind::Index { object, index } => {
                        let obj_ty = self.check_expr(object);
                        let idx_ty = self.check_expr(index);
                        match obj_ty {
                            Ty::List(elem) => {
                                if idx_ty != Ty::I32 {
                                    self.diags.push(Diagnostic::error(
                                        index.span,
                                        "list index must be `i32`",
                                    ));
                                }
                                if *elem != val_ty {
                                    self.diags.push(Diagnostic::error(
                                        value.span,
                                        format!("expected {:?}, found {:?}", elem, val_ty),
                                    ));
                                }
                            }
                            Ty::Map => {}
                            _ => {
                                self.diags.push(Diagnostic::error(
                                    object.span,
                                    "index assignment requires a `List<T>` or `map`",
                                ));
                            }
                        }
                    }
                    _ => {
                        self.diags
                            .push(Diagnostic::error(target.span, "invalid assignment target"));
                    }
                }
            }
            StmtKind::If {
                cond,
                then_block,
                else_block,
            } => {
                let cond_ty = self.check_expr(cond);
                if cond_ty != Ty::Bool {
                    self.diags.push(Diagnostic::error(
                        cond.span,
                        "if condition must be `bool`",
                    ));
                }
                self.push_scope();
                for s in then_block {
                    self.check_stmt(s);
                }
                self.pop_scope();
                if let Some(eb) = else_block {
                    self.push_scope();
                    for s in eb {
                        self.check_stmt(s);
                    }
                    self.pop_scope();
                }
            }
            StmtKind::While { cond, body } => {
                let cond_ty = self.check_expr(cond);
                if cond_ty != Ty::Bool {
                    self.diags.push(Diagnostic::error(
                        cond.span,
                        "while condition must be `bool`",
                    ));
                }
                self.push_scope();
                self.loop_depth += 1;
                for s in body {
                    self.check_stmt(s);
                }
                self.loop_depth -= 1;
                self.pop_scope();
            }
            StmtKind::ForRange {
                var,
                start,
                end,
                body,
            } => {
                let st = self.check_expr(start);
                let en = self.check_expr(end);
                if st != Ty::I32 || en != Ty::I32 {
                    self.diags.push(Diagnostic::error(
                        stmt.span,
                        "for range bounds must be `i32`",
                    ));
                }
                self.push_scope();
                self.define(var.clone(), Ty::I32, false);
                self.loop_depth += 1;
                for s in body {
                    self.check_stmt(s);
                }
                self.loop_depth -= 1;
                self.pop_scope();
            }
            StmtKind::Repeat { count, body } => {
                let ct = self.check_expr(count);
                if ct != Ty::I32 {
                    self.diags.push(Diagnostic::error(
                        count.span,
                        "repeat count must be `i32`",
                    ));
                }
                self.push_scope();
                self.loop_depth += 1;
                for s in body {
                    self.check_stmt(s);
                }
                self.loop_depth -= 1;
                self.pop_scope();
            }
            StmtKind::Break => {
                if self.loop_depth == 0 {
                    self.diags.push(Diagnostic::error(
                        stmt.span,
                        "`break` can only be used inside a loop",
                    ));
                }
            }
            StmtKind::Continue => {
                if self.loop_depth == 0 {
                    self.diags.push(Diagnostic::error(
                        stmt.span,
                        "`continue` can only be used inside a loop",
                    ));
                }
            }
            StmtKind::Return(opt) => {
                let ret_ty = opt.as_ref().map_or(Ty::Void, |e| self.check_expr(e));
                if self.inferring_ret {
                    match &self.inferred_ret {
                        None => {
                            self.inferred_ret = Some(ret_ty);
                        }
                        Some(expected) if *expected != ret_ty => {
                            self.diags.push(Diagnostic::error(
                                stmt.span,
                                format!(
                                    "return type mismatch: expected {:?}, found {:?}",
                                    expected, ret_ty
                                ),
                            ));
                        }
                        Some(_) => {}
                    }
                } else if ret_ty != self.current_ret {
                    self.diags.push(Diagnostic::error(
                        stmt.span,
                        format!(
                            "return type mismatch: expected {:?}, found {:?}",
                            self.current_ret, ret_ty
                        ),
                    ));
                }
            }
            StmtKind::Expr(e) => {
                self.check_expr(e);
            }
        }
    }

    fn record(&mut self, span: Span, ty: Ty) -> Ty {
        self.expr_types.insert((span.start, span.end), ty.clone());
        ty
    }

    fn check_expr(&mut self, expr: &Expr) -> Ty {
        let ty = match &expr.kind {
            ExprKind::Int(_) => Ty::I32,
            ExprKind::Float(_) => Ty::F64,
            ExprKind::Bool(_) => Ty::Bool,
            ExprKind::Str(_) => Ty::Str,
            ExprKind::Nil => Ty::Nil,
            ExprKind::Ident(name) => {
                if let Some(b) = self.lookup(name) {
                    b.ty.clone()
                } else if self.enums.contains_key(name) {
                    Ty::Enum(name.clone())
                } else {
                    self.diags.push(Diagnostic::error(
                        expr.span,
                        format!("undefined variable `{}`", name),
                    ));
                    Ty::Void
                }
            }
            ExprKind::Unary { op, expr: inner } => {
                let t = self.check_expr(inner);
                match op {
                    UnaryOp::Neg if matches!(t, Ty::I32 | Ty::F64 | Ty::Vec2 | Ty::Vec3 | Ty::Color) => t,
                    UnaryOp::Not if t == Ty::Bool => Ty::Bool,
                    _ => {
                        self.diags.push(Diagnostic::error(
                            expr.span,
                            format!("invalid unary operand type {:?}", t),
                        ));
                        Ty::Void
                    }
                }
            }
            ExprKind::Binary { op, left, right } => {
                let lt = self.check_expr(left);
                let rt = self.check_expr(right);
                match op {
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod => {
                        if lt == Ty::Vec3 && rt == Ty::Vec3 && matches!(op, BinOp::Add | BinOp::Sub)
                        {
                            Ty::Vec3
                        } else if lt == Ty::Vec3 && rt == Ty::F64 && matches!(op, BinOp::Mul) {
                            Ty::Vec3
                        } else if lt == Ty::Vec2 && rt == Ty::Vec2 && matches!(op, BinOp::Add | BinOp::Sub)
                        {
                            Ty::Vec2
                        } else if lt == Ty::Vec2 && rt == Ty::F64 && matches!(op, BinOp::Mul) {
                            Ty::Vec2
                        } else if lt == Ty::Str && rt == Ty::Str && matches!(op, BinOp::Add) {
                            Ty::Str
                        } else if lt == rt && matches!(lt, Ty::I32 | Ty::F64) {
                            lt
                        } else if matches!((&lt, &rt), (Ty::I32, Ty::F64) | (Ty::F64, Ty::I32)) {
                            Ty::F64
                        } else {
                            self.diags.push(Diagnostic::error(
                                expr.span,
                                format!("incompatible types {:?} and {:?}", lt, rt),
                            ));
                            Ty::Void
                        }
                    }
                    BinOp::Eq | BinOp::Neq => {
                        if lt != rt {
                            self.diags.push(Diagnostic::error(
                                expr.span,
                                format!("cannot compare {:?} and {:?}", lt, rt),
                            ));
                        }
                        Ty::Bool
                    }
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        if lt != rt || !matches!(lt, Ty::I32 | Ty::F64) {
                            self.diags.push(Diagnostic::error(
                                expr.span,
                                format!("ordering comparison requires matching numeric types, found {:?} and {:?}", lt, rt),
                            ));
                        }
                        Ty::Bool
                    }
                    BinOp::And | BinOp::Or => {
                        if lt != Ty::Bool || rt != Ty::Bool {
                            self.diags.push(Diagnostic::error(
                                expr.span,
                                "logical operators require `bool` operands",
                            ));
                        }
                        Ty::Bool
                    }
                }
            }
            ExprKind::Call { callee, args } => {
                let mut arg_tys = Vec::with_capacity(args.len());
                for a in args {
                    arg_tys.push(self.check_expr(a));
                }
                if let ExprKind::Field { object, field } = &callee.kind {
                    let from_super = matches!(&object.kind, ExprKind::Ident(n) if n == "super");
                    let ot = if from_super {
                        let Some(shape) = self.current_shape.clone() else {
                            self.diags.push(Diagnostic::error(
                                object.span,
                                "`super` is only valid inside a shape method",
                            ));
                            return Ty::Void;
                        };
                        let Some(parent) = self.shape_parents.get(&shape).cloned() else {
                            self.diags.push(Diagnostic::error(
                                object.span,
                                format!("shape `{shape}` has no parent for `super`"),
                            ));
                            return Ty::Void;
                        };
                        Ty::Struct(parent)
                    } else {
                        self.check_expr(object)
                    };
                    if let Ty::Struct(sname) = ot {
                        if self.methods.contains_key(&(sname.clone(), field.clone())) {
                            if let Some(sig) = self.fn_sigs.get(&format!("{sname}.{field}")).cloned() {
                                if arg_tys.len() != sig.params.len().saturating_sub(1) {
                                    self.diags.push(Diagnostic::error(
                                        expr.span,
                                        format!(
                                            "method `{field}` expects {} arguments, found {}",
                                            sig.params.len().saturating_sub(1),
                                            arg_tys.len()
                                        ),
                                    ));
                                }
                                sig.ret
                            } else {
                                Ty::Void
                            }
                        } else {
                            self.diags.push(Diagnostic::error(
                                expr.span,
                                format!("unknown method `{field}` on `{sname}`"),
                            ));
                            Ty::Void
                        }
                    } else {
                        self.diags.push(Diagnostic::error(
                            callee.span,
                            "method call requires a shape instance",
                        ));
                        Ty::Void
                    }
                } else if let ExprKind::Ident(name) = &callee.kind {
                    if name == "super" {
                        Ty::Void
                    } else if let Some(sig) = self.fn_sigs.get(name).cloned() {
                        if name == "list_len" && arg_tys.len() == 1 {
                            if !matches!(arg_tys[0], Ty::List(_)) {
                                self.diags.push(Diagnostic::error(
                                    args[0].span,
                                    "list_len expects a List<T>",
                                ));
                            }
                            sig.ret
                        } else if name == "list_push" && arg_tys.len() == 2 {
                            match &arg_tys[0] {
                                Ty::List(elem_ty) => {
                                    if **elem_ty != arg_tys[1] {
                                        self.diags.push(Diagnostic::error(
                                            args[1].span,
                                            format!(
                                                "list_push element type mismatch: expected {:?}, found {:?}",
                                                elem_ty, arg_tys[1]
                                            ),
                                        ));
                                    }
                                }
                                _ => {
                                    self.diags.push(Diagnostic::error(
                                        args[0].span,
                                        "list_push expects a List<T> as first argument",
                                    ));
                                }
                            }
                            Ty::Void
                        } else if name == "list_pop" && arg_tys.len() == 1 {
                            match &arg_tys[0] {
                                Ty::List(elem_ty) => (**elem_ty).clone(),
                                _ => {
                                    self.diags.push(Diagnostic::error(
                                        args[0].span,
                                        "list_pop expects a List<T>",
                                    ));
                                    Ty::Nil
                                }
                            }
                        } else if sig.params.len() != arg_tys.len() {
                            self.diags.push(Diagnostic::error(
                                expr.span,
                                format!(
                                    "function `{}` expects {} arguments, got {}",
                                    name,
                                    sig.params.len(),
                                    arg_tys.len()
                                ),
                            ));
                            sig.ret
                        } else {
                            for (i, (expected, actual)) in
                                sig.params.iter().zip(arg_tys.iter()).enumerate()
                            {
                                if expected != actual {
                                    self.diags.push(Diagnostic::error(
                                        args[i].span,
                                        format!(
                                            "argument {} type mismatch: expected {:?}, found {:?}",
                                            i, expected, actual
                                        ),
                                    ));
                                }
                            }
                            sig.ret
                        }
                    } else {
                        self.diags.push(Diagnostic::error(
                            callee.span,
                            format!("undefined function `{}`", name),
                        ));
                        Ty::Void
                    }
                } else {
                    self.diags
                        .push(Diagnostic::error(callee.span, "callee must be a function name"));
                    Ty::Void
                }
            }
            ExprKind::Field { object, field } => {
                let ot = self.check_expr(object);
                match ot {
                    Ty::Vec2 if matches!(field.as_str(), "x" | "y") => Ty::F64,
                    Ty::Vec3 if matches!(field.as_str(), "x" | "y" | "z") => Ty::F64,
                    Ty::Color if matches!(field.as_str(), "r" | "g" | "b" | "a") => Ty::F64,
                    Ty::Enum(ref ename) => {
                        if self
                            .enums
                            .get(ename)
                            .is_some_and(|vs| vs.contains_key(field))
                        {
                            Ty::I32
                        } else {
                            self.diags.push(Diagnostic::error(
                                expr.span,
                                format!("unknown variant `{}` on enum `{}`", field, ename),
                            ));
                            Ty::Void
                        }
                    }
                    Ty::Struct(ref sname) => self
                        .structs
                        .get(sname)
                        .and_then(|fs| fs.get(field).cloned())
                        .unwrap_or_else(|| {
                            self.diags.push(Diagnostic::error(
                                expr.span,
                                format!("unknown field `{}` on `{}`", field, sname),
                            ));
                            Ty::Void
                        }),
                    _ => {
                        self.diags.push(Diagnostic::error(
                            expr.span,
                            format!("field access `{}` not valid on {:?}", field, ot),
                        ));
                        Ty::Void
                    }
                }
            }
            ExprKind::Index { object, index } => {
                let ot = self.check_expr(object);
                let it = self.check_expr(index);
                match ot {
                    Ty::List(elem) => {
                        if it != Ty::I32 {
                            self.diags
                                .push(Diagnostic::error(index.span, "index must be `i32`"));
                        }
                        *elem
                    }
                    Ty::Map => Ty::F64,
                    _ => {
                        self.diags
                            .push(Diagnostic::error(object.span, "indexing requires `List<T>` or `map`"));
                        Ty::Void
                    }
                }
            }
            ExprKind::ListLit(items) => {
                if items.is_empty() {
                    Ty::List(Box::new(Ty::F64))
                } else {
                    let first = self.check_expr(&items[0]);
                    for item in &items[1..] {
                        let t = self.check_expr(item);
                        if t != first {
                            self.diags.push(Diagnostic::error(
                                item.span,
                                format!("list element type mismatch: expected {:?}, found {:?}", first, t),
                            ));
                        }
                    }
                    Ty::List(Box::new(first))
                }
            }
            ExprKind::Vec3Lit { x, y, z } => {
                for comp in [x, y, z] {
                    let t = self.check_expr(comp);
                    if t != Ty::F64 {
                        self.diags.push(Diagnostic::error(
                            comp.span,
                            "Vec3 components must be `f64`",
                        ));
                    }
                }
                Ty::Vec3
            }
            ExprKind::Vec2Lit { x, y } => {
                for comp in [x, y] {
                    let t = self.check_expr(comp);
                    if t != Ty::F64 {
                        self.diags.push(Diagnostic::error(
                            comp.span,
                            "Vec2 components must be `f64`",
                        ));
                    }
                }
                Ty::Vec2
            }
            ExprKind::ColorLit { r, g, b, a } => {
                for comp in [r, g, b, a] {
                    let t = self.check_expr(comp);
                    if t != Ty::F64 {
                        self.diags.push(Diagnostic::error(
                            comp.span,
                            "Color components must be `f64`",
                        ));
                    }
                }
                Ty::Color
            }
            ExprKind::MapLit(entries) => {
                for (k, v) in entries {
                    self.check_expr(k);
                    self.check_expr(v);
                }
                Ty::Map
            }
        };
        self.record(expr.span, ty)
    }
}
