use bbe_bb::{Value, Vm, compile_source};
use bbe_bb_bench::{
    BB_FIB_SRC, BB_SUM_SRC, BB_VEC3_SRC, LUA_FIB_SRC, LUA_SUM_SRC, LUA_VEC3_SRC, TransformComp,
    VelocityComp, make_ecs_world_10k,
};
use criterion::{Criterion, black_box, criterion_group, criterion_main};
use mlua::Lua;

fn bench_fib(c: &mut Criterion) {
    let bb_mod = compile_source(BB_FIB_SRC).unwrap();
    let mut bb_vm = Vm::new(bb_mod);

    let lua = Lua::new();
    lua.load(LUA_FIB_SRC).exec().unwrap();
    let lua_fn: mlua::Function = lua.globals().get("fib").unwrap();

    let mut group = c.benchmark_group("fib_24");
    group.bench_function("bb_vm", |b| {
        b.iter(|| black_box(bb_vm.call("fib", &[Value::from_i32(24)]).unwrap()))
    });
    group.bench_function("lua_5_4", |b| {
        b.iter(|| black_box(lua_fn.call::<i32>(24).unwrap()))
    });
    group.finish();
}

fn bench_vec3_10k(c: &mut Criterion) {
    let bb_mod = compile_source(BB_VEC3_SRC).unwrap();
    let mut bb_vm = Vm::new(bb_mod);

    let lua = Lua::new();
    lua.load(LUA_VEC3_SRC).exec().unwrap();
    let lua_fn: mlua::Function = lua.globals().get("vec3_bench").unwrap();

    let mut group = c.benchmark_group("vec3_10k");
    group.bench_function("bb_vm", |b| {
        b.iter(|| black_box(bb_vm.call("vec3_bench", &[Value::from_i32(10_000)]).unwrap()))
    });
    group.bench_function("lua_5_4", |b| {
        b.iter(|| black_box(lua_fn.call::<f64>(10_000).unwrap()))
    });
    group.finish();
}

fn bench_sum_10k(c: &mut Criterion) {
    let bb_mod = compile_source(BB_SUM_SRC).unwrap();
    let mut bb_vm = Vm::new(bb_mod);

    let lua = Lua::new();
    lua.load(LUA_SUM_SRC).exec().unwrap();
    let lua_fn: mlua::Function = lua.globals().get("sum_bench").unwrap();

    let mut group = c.benchmark_group("sum_10k");
    group.bench_function("bb_vm", |b| {
        b.iter(|| black_box(bb_vm.call("sum_bench", &[Value::from_i32(10_000)]).unwrap()))
    });
    group.bench_function("lua_5_4", |b| {
        b.iter(|| black_box(lua_fn.call::<i32>(10_000).unwrap()))
    });
    group.finish();
}

fn bench_ecs_10k(c: &mut Criterion) {
    let mut world = make_ecs_world_10k();
    c.bench_function("ecs_transform_10k", |b| {
        b.iter(|| {
            world.query_slices_mut::<TransformComp, VelocityComp, _>(|_, ts, vs| {
                for (t, v) in ts.iter_mut().zip(vs.iter()) {
                    t.pos += v.vel * 0.016;
                }
            });
        })
    });
}

criterion_group!(benches, bench_fib, bench_vec3_10k, bench_sum_10k, bench_ecs_10k);
criterion_main!(benches);
