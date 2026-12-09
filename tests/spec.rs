//! The executable spec: the Gherkin features in `features/`, plus the standard ones neoc-module-spec ships (require,
//! types, performance), run against the built module as a black box by the neoc module kit (`neoc-kit spec`).
//!
//! Every scenario is one Luau script run by the kit's neoc. The module's `manager()` answers with the machine's own
//! service manager unless `NEOC_SERVICE_MANAGER=mock` is in the environment, and a spec must never ask or change the
//! services of the machine it runs on, so `main` sets it for every neoc the spec starts: `manager()` is then the
//! process's mock manager, and `mock()` is a manager of the script's own. No scenario opens a real manager.

use cucumber::{gherkin::Step, when};
use neoc_module_spec::Spec;

/// `When I run this script:` and a doc string: the script is the body of a function whose first result the Then steps
/// judge, with `service_manager` bound to the module.
#[when(regex = r"^I run this script:$")]
fn run_script(world: &mut Spec, step: &Step) {
    let script = step
        .docstring
        .as_deref()
        .expect("the step has a doc string with the script");
    world.call = Some(format!("(function()\n{script}\nend)()"));
}

fn main() {
    // SAFETY: nothing else has started: no thread reads the environment yet, and every neoc the spec runs inherits it.
    unsafe { std::env::set_var("NEOC_SERVICE_MANAGER", "mock") };
    // NeoC's graphical (Miette) diagnostics wrap long lines, splitting the module path in the missing-module message
    // (`neoc-` / `service_manager.so`) so the shared spec's exact-path assertion fails. Plain output keeps it whole.
    // SAFETY: as above.
    unsafe { std::env::set_var("NO_GRAPHICS", "1") };
    neoc_module_spec::run(env!("CARGO_MANIFEST_DIR"));
}
