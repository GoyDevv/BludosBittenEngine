# Backrooms Level 0
on once {
    set_var("yaw", -90.0)
    set_var("pitch", -2.0)
    set_var("step_timer", 0.0)
    set_var("step_i", 0.0)
    set_var("won", 0.0)
    set_var("wander_t", 0.0)
    set_var("wander_i", 0.0)
    set_var("flicker_t", 0.0)
    set_active_camera(363)
    set_fov(363, 72.0)
    set_fog(1, 0.55, 0.50, 0.34, 0.009)
    set_sky_exposure(1.06)
    set_gi_preset("indoor")
    set_gi_enabled(1)
    set_gi_intensity(1.22)
    set_gi_bounce(1.15)
    set_gi_multi_bounce(1)
    set_gi_sky(0.01)
    set_gi_sun_bounce(0.04)
    set_gi_albedo(0.86)
    set_gi_ambient(0.018)
    set_gi_range(16.0)
    play_sound(368)
    set_rot(362, 0.0, -90.0, 0.0)
    set_rot(363, -2.0, 0.0, 0.0)
    set_ui_text(375, "LEVEL 0")
}

on repeat(dt) {
    bite yaw = get_var("yaw")
    bite pitch = get_var("pitch")
    bite mx = get_mouse_dx()
    bite my = get_mouse_dy()
    yaw = yaw - mx * 0.14
    pitch = clamp(pitch - my * 0.12, -78.0, 78.0)
    set_var("yaw", yaw)
    set_var("pitch", pitch)
    set_rot(362, 0.0, yaw, 0.0)
    set_rot(363, pitch, 0.0, 0.0)

    bite ix = get_joystick_x(376)
    bite iz = get_joystick_y(376)
    if is_key_down("A") > 0.5 {
        ix = ix - 1.0
    }
    if is_key_down("D") > 0.5 {
        ix = ix + 1.0
    }
    if is_key_down("W") > 0.5 {
        iz = iz + 1.0
    }
    if is_key_down("S") > 0.5 {
        iz = iz - 1.0
    }
    bite mag = sqrt(ix * ix + iz * iz)
    if mag > 1.0 {
        ix = ix / mag
        iz = iz / mag
    }
    bite speed = 3.35
    if is_key_down("Shift") > 0.5 or is_key_down("F") > 0.5 or is_key_down("West") > 0.5 or is_button_pressed(378) > 0.5 {
        speed = 5.1
    }
    bite fx = get_forward_x(362)
    bite fz = get_forward_z(362)
    bite rx = get_right_x(362)
    bite rz = get_right_z(362)
    bite vx = (rx * ix + fx * iz) * speed
    bite vz = (rz * ix + fz * iz) * speed
    bite vy = -9.8
    if is_on_floor(362) > 0.5 {
        vy = -1.2
    }
    move_and_slide(362, vx * dt, vy * dt, vz * dt)

    bite moving = abs(ix) + abs(iz)
    bite step_timer = get_var("step_timer")
    bite step_i = get_var("step_i")
    if moving > 0.1 and is_on_floor(362) > 0.5 {
        step_timer = step_timer + dt
        bite pace = 0.46
        if speed > 4.0 {
            pace = 0.32
        }
        if step_timer >= pace {
            step_timer = 0.0
            if step_i < 0.5 {
                play_sound(369)
            } elif step_i < 1.5 {
                play_sound(370)
            } elif step_i < 2.5 {
                play_sound(371)
            } else {
                play_sound(372)
            }
            step_i = step_i + 1.0
            if step_i >= 4.0 {
                step_i = 0.0
            }
        }
    } else {
        step_timer = 0.4
    }
    set_var("step_timer", step_timer)
    set_var("step_i", step_i)

    bite flicker_t = get_var("flicker_t") + dt
    set_var("flicker_t", flicker_t)
    bite lights = [291, 293, 295, 297, 299, 301, 303, 305, 307, 309, 311, 313, 315, 317, 319, 321, 323, 325, 327, 329, 331, 333, 335, 337, 339, 341, 343, 345, 347, 349, 351, 353, 355, 357, 359, 361]
    bite lamps = [290, 292, 294, 296, 298, 300, 302, 304, 306, 308, 310, 312, 314, 316, 318, 320, 322, 324, 326, 328, 330, 332, 334, 336, 338, 340, 342, 344, 346, 348, 350, 352, 354, 356, 358, 360]
    bite nlights = list_len(lights)
    bite lf = 0.0
    for li in 0..nlights {
        bite wave = sin(flicker_t * (6.4 + lf * 0.31) + lf)
        bite buzz = 6.2 + wave * 1.05
        bite cycle = sin(flicker_t * 0.31 + lf * 1.7)
        if cycle < -0.72 {
            bite fade = clamp((cycle + 1.0) / 0.28, 0.0, 1.0)
            buzz = buzz * fade
        }
        if wave < -0.86 {
            buzz = buzz * 0.18
        }
        set_light_intensity(lights[li], buzz)
        set_emissive(lamps[li], 1.0, 0.96, 0.78, buzz * 2.1)
        lf = lf + 1.0
    }

    bite wander_t = get_var("wander_t") + dt * 0.55
    bite wi = get_var("wander_i")
    bite wx = -6.225
    bite wz = -22.825
    bite nx = -2.075
    bite nz = -22.825
    if wi > -0.5 and wi < 0.5 {
        wx = -6.225
        wz = -22.825
        nx = -2.075
        nz = -22.825
    }
    if wi > 0.5 and wi < 1.5 {
        wx = -2.075
        wz = -22.825
        nx = -2.075
        nz = -18.675
    }
    if wi > 1.5 and wi < 2.5 {
        wx = -2.075
        wz = -18.675
        nx = -2.075
        nz = -14.525
    }
    if wi > 2.5 and wi < 3.5 {
        wx = -2.075
        wz = -14.525
        nx = 2.075
        nz = -14.525
    }
    if wi > 3.5 and wi < 4.5 {
        wx = 2.075
        wz = -14.525
        nx = 2.075
        nz = -18.675
    }
    if wi > 4.5 and wi < 5.5 {
        wx = 2.075
        wz = -18.675
        nx = 6.225
        nz = -18.675
    }
    if wi > 5.5 and wi < 6.5 {
        wx = 6.225
        wz = -18.675
        nx = 6.225
        nz = -22.825
    }
    if wi > 6.5 and wi < 7.5 {
        wx = 6.225
        wz = -22.825
        nx = 10.375
        nz = -22.825
    }
    if wi > 7.5 and wi < 8.5 {
        wx = 10.375
        wz = -22.825
        nx = 14.525
        nz = -22.825
    }
    if wi > 8.5 and wi < 9.5 {
        wx = 14.525
        wz = -22.825
        nx = 14.525
        nz = -18.675
    }
    if wi > 9.5 and wi < 10.5 {
        wx = 14.525
        wz = -18.675
        nx = 14.525
        nz = -14.525
    }
    if wi > 10.5 and wi < 11.5 {
        wx = 14.525
        wz = -14.525
        nx = 14.525
        nz = -10.375
    }
    if wi > 11.5 and wi < 12.5 {
        wx = 14.525
        wz = -10.375
        nx = 14.525
        nz = -6.225
    }
    if wi > 12.5 and wi < 13.5 {
        wx = 14.525
        wz = -6.225
        nx = 14.525
        nz = -2.075
    }
    if wi > 13.5 and wi < 14.5 {
        wx = 14.525
        wz = -2.075
        nx = -6.225
        nz = -22.825
    }
    if wander_t >= 1.0 {
        wander_t = wander_t - 1.0
        wi = wi + 1.0
        if wi >= 15.0 {
            wi = 0.0
        }
        set_var("wander_i", wi)
    }
    set_var("wander_t", wander_t)
    wx = wx + (nx - wx) * wander_t
    wz = wz + (nz - wz) * wander_t
    set_pos(366, wx, 0.92, wz)
    set_rot(366, 0.0, rad_to_deg(atan2(nx - wx, nz - wz)), 0.0)

    bite won = get_var("won")
    bite near = 0.0
    bite ex = get_pos_x(362)
    bite ez = get_pos_z(362)
    bite ddx = get_pos_x(364) - ex
    bite ddz = get_pos_z(364) - ez
    if elapsed() > 1.0 and sqrt(ddx * ddx + ddz * ddz) < 1.85 and abs(ex) + abs(ez) > 1.0 {
        near = 1.0
    }
    if won < 0.5 and near > 0.5 and (is_key_down("E") > 0.5 or is_key_down("Space") > 0.5 or is_key_down("South") > 0.5 or is_button_pressed(379) > 0.5 or is_button_clicked(379) > 0.5) {
        won = 1.0
        play_sound(373)
        set_visible(364, 0)
        set_ui_text(375, "EXIT FOUND")
    }
    set_var("won", won)
}

on trigger(other) {
    if get_var("won") < 0.5 {
        set_ui_text(375, "LEVEL 0")
    }
}
