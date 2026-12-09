//! Unit benches: instructions per call of the module's own functions, counted by callgrind (gungraun), with Luau
//! embedded. Deterministic, so a change of 1% shows. The neoc module kit runs them (`kit units`, and
//! `-- --save-baseline=NAME` / `-- --baseline=NAME` to compare).
//!
//! Everything runs against the in-memory manager (`mock`): a bench never asks the services of the machine it runs on.
//! The seeds are bench/workloads.lua's, the ones the kit's bench times against Lute. Each bench builds its Lua state and
//! manager in a setup that is not counted, and returns the state, so that dropping it is not counted either.
//!
//! There is no floor bench that isolates the wrapped `service-manager` crate: it registers, starts and stops real
//! services, which a bench must not do, and everything the mock manager does is this module's own code.

use std::hint::black_box;

use gungraun::prelude::*;
use neoc_module::mlua::prelude::*;

/// bench/workloads.lua, run.
fn workloads(lua: &Lua) -> LuaTable {
    lua.load(include_str!("../bench/workloads.lua"))
        .eval()
        .expect("workloads.lua runs")
}

/// A Lua state as neoc sets one up, the module's table in it, and a mock manager of `count` services.
fn manager(count: usize) -> (Lua, LuaAnyUserData, String) {
    let lua = neoc_module::testing::lua();
    let exports = service_manager::service_manager(&lua).unwrap();
    let workloads = workloads(&lua);
    let seeds: LuaValue = workloads
        .get::<LuaFunction>("seeds")
        .unwrap()
        .call(count)
        .unwrap();
    let manager: LuaAnyUserData = exports
        .get::<LuaFunction>("mock")
        .unwrap()
        .call(seeds)
        .unwrap();
    let label: String = workloads
        .get::<LuaFunction>("label")
        .unwrap()
        .call(count)
        .unwrap();
    (lua, manager, label)
}

fn method(manager: &LuaAnyUserData, name: &str) -> LuaFunction {
    manager.get(name).unwrap()
}

// mock: a manager seeded with services, through the module's function.
#[library_benchmark]
#[bench::small(args = (25), setup = seeded)]
#[bench::large(args = (2000), setup = seeded)]
fn mock((lua, mock, seeds): (Lua, LuaFunction, LuaValue)) -> (Lua, LuaValue) {
    let manager: LuaValue = black_box(&mock).call(black_box(seeds)).unwrap();
    (lua, manager)
}

fn seeded(count: usize) -> (Lua, LuaFunction, LuaValue) {
    let lua = neoc_module::testing::lua();
    let exports = service_manager::service_manager(&lua).unwrap();
    let seeds = workloads(&lua)
        .get::<LuaFunction>("seeds")
        .unwrap()
        .call(count)
        .unwrap();
    (lua, exports.get("mock").unwrap(), seeds)
}

// list: every service, sorted, as tables.
#[library_benchmark]
#[bench::small(args = (25), setup = listing)]
#[bench::large(args = (2000), setup = listing)]
fn list((lua, list, manager): (Lua, LuaFunction, LuaAnyUserData)) -> (Lua, LuaValue) {
    let services: LuaValue = black_box(&list).call(black_box(manager)).unwrap();
    (lua, services)
}

fn listing(count: usize) -> (Lua, LuaFunction, LuaAnyUserData) {
    let (lua, manager, _) = manager(count);
    (lua, method(&manager, "list"), manager)
}

// get: one service by label.
#[library_benchmark]
#[bench::small(args = (25), setup = getting)]
#[bench::large(args = (2000), setup = getting)]
fn get((lua, get, manager, label): (Lua, LuaFunction, LuaAnyUserData, String)) -> (Lua, LuaValue) {
    let service: LuaValue = black_box(&get)
        .call((black_box(manager), black_box(label)))
        .unwrap();
    (lua, service)
}

fn getting(count: usize) -> (Lua, LuaFunction, LuaAnyUserData, String) {
    let (lua, manager, label) = manager(count);
    (lua, method(&manager, "get"), manager, label)
}

// start, stop and restart: one service changes state and is answered as it now is.
#[library_benchmark]
#[bench::start(args = ("start"), setup = control_setup)]
#[bench::stop(args = ("stop"), setup = control_setup)]
#[bench::restart(args = ("restart"), setup = control_setup)]
fn control(
    (lua, call, manager, label): (Lua, LuaFunction, LuaAnyUserData, String),
) -> (Lua, LuaValue) {
    let service: LuaValue = black_box(&call)
        .call((black_box(manager), black_box(label)))
        .unwrap();
    (lua, service)
}

fn control_setup(name: &str) -> (Lua, LuaFunction, LuaAnyUserData, String) {
    let (lua, manager, label) = manager(25);
    (lua, method(&manager, name), manager, label)
}

// configure: three settings of one service change, the rest stay.
#[library_benchmark]
#[bench::three_settings(setup = configuring)]
fn configure(
    (lua, configure, manager, label, patch): (Lua, LuaFunction, LuaAnyUserData, String, LuaTable),
) -> (Lua, LuaValue) {
    let service: LuaValue = black_box(&configure)
        .call((black_box(manager), black_box(label), black_box(patch)))
        .unwrap();
    (lua, service)
}

fn configuring() -> (Lua, LuaFunction, LuaAnyUserData, String, LuaTable) {
    let (lua, manager, label) = manager(25);
    let patch = lua.create_table().unwrap();
    patch.set("autostart", true).unwrap();
    patch.set("restart", "always").unwrap();
    patch.set("restart_delay_secs", 7).unwrap();
    (lua, method(&manager, "configure"), manager, label, patch)
}

// a refusal: the typed error a locked service answers, which costs a script one table.
#[library_benchmark]
#[bench::locked(setup = refusing)]
fn refusal((lua, stop, manager): (Lua, LuaFunction, LuaAnyUserData)) -> (Lua, LuaValue) {
    let error: LuaValue = black_box(&stop)
        .call((black_box(manager), "locked"))
        .unwrap();
    (lua, error)
}

fn refusing() -> (Lua, LuaFunction, LuaAnyUserData) {
    let lua = neoc_module::testing::lua();
    let exports = service_manager::service_manager(&lua).unwrap();
    let seeds = lua
        .load(r#"return { { label = "locked", state = "running", locked = true } }"#)
        .eval::<LuaValue>()
        .unwrap();
    let manager: LuaAnyUserData = exports
        .get::<LuaFunction>("mock")
        .unwrap()
        .call(seeds)
        .unwrap();
    (lua, method(&manager, "stop"), manager)
}

library_benchmark_group!(
    name = units,
    benchmarks = [mock, list, get, control, configure, refusal]
);
main!(library_benchmark_groups = units);
