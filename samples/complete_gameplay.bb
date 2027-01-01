enum Mode {
    Idle = 0,
    Run = 1
}

shape Actor {
    hp: num
    name: text
}

export bite speed: num = 4.5 range(0.0, 12.0)
export bite mode: int = 1 enum("Idle", "Run")
bite hero = Actor(100.0, "Ada")
bite bag = { "coins": 0.0 }

on ready {
    log_text(project_get_text("app_name"))
    set_gi_preset(project_get_text("gi_quality"))
}

on update(dt) {
    if touch_count() > 0 {
        bite mx = touch_x(0)
        log(mx)
    }
    if is_action_down("jump") or is_mouse_just_pressed(0) {
        hero.hp = hero.hp
    }
    bite n = overlap_sphere_count(0.0, 1.0, 0.0, 2.0)
    if n > 0 {
        log(overlap_sphere_node(0.0, 1.0, 0.0, 2.0, 0))
    }
    bag["coins"] = bag["coins"] + speed * dt
}
