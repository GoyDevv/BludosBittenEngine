#![deny(warnings)]

use bbe_bb::{Value, Vm, compile_source};
use bbe_core::Vec3;
use bbe_ecs::World;
use mlua::Lua;

pub const BB_FIB_SRC: &str = r#"
fn fib(n: i32) -> i32 {
    if n <= 1 {
        return n
    }
    return fib(n - 1) + fib(n - 2)
}
"#;

pub const LUA_FIB_SRC: &str = r#"
function fib(n)
    if n <= 1 then
        return n
    end
    return fib(n - 1) + fib(n - 2)
end
"#;

pub const BB_VEC3_SRC: &str = r#"
fn vec3_bench(iters: i32) -> f64 {
    var acc = 0.0
    var p = Vec3(1.0, 2.0, 3.0)
    let v = Vec3(0.016, 0.032, -0.008)
    for i in 0..iters {
        p = p + v * 1.5
        acc = acc + vec3_dot(p, v)
    }
    return acc
}
"#;

pub const LUA_VEC3_SRC: &str = r#"
function vec3_bench(iters)
    local acc = 0.0
    local px, py, pz = 1.0, 2.0, 3.0
    local vx, vy, vz = 0.016, 0.032, -0.008
    for i = 0, iters - 1 do
        local sx, sy, sz = vx * 1.5, vy * 1.5, vz * 1.5
        px, py, pz = px + sx, py + sy, pz + sz
        acc = acc + (px * vx + py * vy + pz * vz)
    end
    return acc
end
"#;

pub const BB_SUM_SRC: &str = r#"
fn sum_bench(n: i32) -> i32 {
    var s = 0
    for i in 0..n {
        s = s + i
    }
    return s
}
"#;

pub const LUA_SUM_SRC: &str = r#"
function sum_bench(n)
    local s = 0
    for i = 0, n - 1 do
        s = s + i
    end
    return s
end
"#;

#[derive(Copy, Clone)]
pub struct TransformComp {
    pub pos: Vec3,
}

#[derive(Copy, Clone)]
pub struct VelocityComp {
    pub vel: Vec3,
}

pub fn make_ecs_world_10k() -> World {
    let mut world = World::new();
    for i in 0..10_000 {
        let e = world.spawn();
        let f = i as f32 * 0.001;
        world.insert(e, TransformComp { pos: Vec3::new(f, 0.0, 0.0) });
        world.insert(e, VelocityComp { vel: Vec3::new(1.0, 2.0, -0.5) });
    }
    world
}

pub fn run_bb_fib(n: i32) -> i32 {
    let Ok(m) = compile_source(BB_FIB_SRC) else {
        return 0;
    };
    let mut vm = Vm::new(m);
    match vm.call("fib", &[Value::from_i32(n)]) {
        Ok(v) => v.as_i32_unchecked(),
        Err(_) => 0,
    }
}

pub fn run_lua_fib(n: i32) -> i32 {
    let lua = Lua::new();
    if lua.load(LUA_FIB_SRC).exec().is_err() {
        return 0;
    }
    let Ok(f) = lua.globals().get::<mlua::Function>("fib") else {
        return 0;
    };
    f.call(n).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::{make_ecs_world_10k, run_bb_fib, run_lua_fib, TransformComp, VelocityComp};
    use bbe_bb::{Value, Vm, compile_source};
    use mlua::Lua;

    #[test]
    fn bb_and_lua_produce_matching_results() {
        assert_eq!(run_bb_fib(15), run_lua_fib(15));

        let m = compile_source(super::BB_SUM_SRC).unwrap();
        let mut vm = Vm::new(m);
        let bb_sum = vm.call("sum_bench", &[Value::from_i32(1000)]).unwrap().as_i32_unchecked();

        let lua = Lua::new();
        lua.load(super::LUA_SUM_SRC).exec().unwrap();
        let f: mlua::Function = lua.globals().get("sum_bench").unwrap();
        let lua_sum: i32 = f.call(1000).unwrap();
        assert_eq!(bb_sum, lua_sum);
    }

    #[test]
    fn ecs_10k_step_runs_cleanly() {
        let mut w = make_ecs_world_10k();
        w.query_slices_mut::<TransformComp, VelocityComp, _>(|_, ts, vs| {
            for (t, v) in ts.iter_mut().zip(vs.iter()) {
                t.pos += v.vel * 0.016;
            }
        });
        assert_eq!(w.entity_count(), 10_000);
    }
}
