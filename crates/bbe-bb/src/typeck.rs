use crate::ast::{BinOp, Expr, ExprKind, FnDecl, Item, Program, Stmt, StmtKind, TypeAnn, UnaryOp};
use crate::span::{Diagnostic, Span};
use std::collections::HashMap;

#[derive(Clone, Eq, PartialEq, Debug)]
pub enum Ty {
    I32,
    F64,
    Bool,
    Str,
    Vec3,
    Void,
    Nil,
    List(Box<Ty>),
    Struct(String),
}

impl Ty {
    pub fn from_ann(ann: &TypeAnn) -> Self {
        match ann {
            TypeAnn::I32 => Ty::I32,
            TypeAnn::F64 => Ty::F64,
            TypeAnn::Bool => Ty::Bool,
            TypeAnn::Str => Ty::Str,
            TypeAnn::Vec3 => Ty::Vec3,
            TypeAnn::Void | TypeAnn::Inferred => Ty::Void,
            TypeAnn::List(inner) => Ty::List(Box::new(Ty::from_ann(inner))),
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
}

pub fn check(program: &Program) -> Result<TypedInfo, Vec<Diagnostic>> {
    let mut checker = Checker {
        fn_sigs: HashMap::new(),
        structs: HashMap::new(),
        scopes: Vec::new(),
        expr_types: HashMap::new(),
        diags: Vec::new(),
        current_ret: Ty::Void,
        inferring_ret: false,
        inferred_ret: None,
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
    checker.fn_sigs.insert("get_mouse_dx".into(), FnSig { params: vec![], ret: Ty::F64 });
    checker.fn_sigs.insert("get_mouse_dy".into(), FnSig { params: vec![], ret: Ty::F64 });

    for item in &program.items {
        match item {
            Item::Struct(s) => {
                let mut fields = HashMap::new();
                for f in &s.fields {
                    fields.insert(f.name.clone(), Ty::from_ann(&f.ty));
                }
                checker.structs.insert(s.name.clone(), fields);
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
        if let Item::Fn(f) = item {
            checker.check_fn(f);
        }
    }

    if checker.diags.is_empty() {
        Ok(TypedInfo {
            fn_sigs: checker.fn_sigs,
            expr_types: checker.expr_types,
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
    scopes: Vec<HashMap<String, Binding>>,
    expr_types: HashMap<(u32, u32), Ty>,
    diags: Vec<Diagnostic>,
    current_ret: Ty,
    inferring_ret: bool,
    inferred_ret: Option<Ty>,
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

    fn lookup(&self, name: &str) -> Option<&Binding> {
        for scope in self.scopes.iter().rev() {
            if let Some(b) = scope.get(name) {
                return Some(b);
            }
        }
        None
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
                    ExprKind::Index { object, index } => {
                        let obj_ty = self.check_expr(object);
                        let idx_ty = self.check_expr(index);
                        if idx_ty != Ty::I32 {
                            self.diags.push(Diagnostic::error(
                                index.span,
                                "list index must be `i32`",
                            ));
                        }
                        if let Ty::List(elem) = obj_ty {
                            if *elem != val_ty {
                                self.diags.push(Diagnostic::error(
                                    value.span,
                                    format!("expected {:?}, found {:?}", elem, val_ty),
                                ));
                            }
                        } else {
                            self.diags.push(Diagnostic::error(
                                object.span,
                                "index assignment requires a `List<T>`",
                            ));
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
                for s in body {
                    self.check_stmt(s);
                }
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
                for s in body {
                    self.check_stmt(s);
                }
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
                for s in body {
                    self.check_stmt(s);
                }
                self.pop_scope();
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
                    UnaryOp::Neg if matches!(t, Ty::I32 | Ty::F64 | Ty::Vec3) => t,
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
                        } else if lt == Ty::Str && rt == Ty::Str && matches!(op, BinOp::Add) {
                            Ty::Str
                        } else if lt == rt && matches!(lt, Ty::I32 | Ty::F64) {
                            lt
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
                if let ExprKind::Ident(name) = &callee.kind {
                    if let Some(sig) = self.fn_sigs.get(name).cloned() {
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
                    Ty::Vec3 if matches!(field.as_str(), "x" | "y" | "z") => Ty::F64,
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
                if it != Ty::I32 {
                    self.diags
                        .push(Diagnostic::error(index.span, "index must be `i32`"));
                }
                if let Ty::List(elem) = ot {
                    *elem
                } else {
                    self.diags
                        .push(Diagnostic::error(object.span, "indexing requires `List<T>`"));
                    Ty::Void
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
        };
        self.record(expr.span, ty)
    }
}
