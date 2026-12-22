//! How a change is guarded, so that the old arrangement comes back even when Settings has crashed
//! or been closed.
//!
//! Settings does not apply a change itself. It writes down the arrangement to go back to and the
//! one to try, and starts a unit of the user's service manager that applies the new one, waits,
//! and, however it ends (the wait running out, being stopped, being killed), puts the old one back
//! unless the file that holds it is gone. The same is done when a session starts, for a computer
//! that was turned off while the question was open. Keeping a change is removing that file. The
//! order of the steps here is what makes that true; the tests run these functions against a
//! machine that dies or fails after any of them.

use super::Arrangement;

/// What the machine can do, one step at a time.
pub trait Guarded {
    /// Whether an arrangement is waiting to be put back.
    fn held(&mut self) -> bool;
    /// Writes down what to go back to, and what to try.
    fn hold(&mut self, previous: &Arrangement, next: &Arrangement) -> Result<(), String>;
    /// Starts the unit that applies what is to be tried and later puts the old one back.
    fn start(&mut self) -> Result<(), String>;
    /// Waits until `next` is in force.
    fn applied(&mut self, next: &Arrangement) -> Result<(), String>;
    /// Forgets what to go back to: from here on nothing goes back.
    fn release(&mut self);
    /// Stops the unit, which puts back whatever is still written down.
    fn stop(&mut self);
}

/// Tries `next`, guarded by `previous`.
pub fn change(
    machine: &mut impl Guarded,
    previous: &Arrangement,
    next: &Arrangement,
) -> Result<(), String> {
    // What is waiting to be put back is older than `previous`: writing over it would lose it.
    if machine.held() {
        return Err("The last change is still going back. Try again in a moment.".to_owned());
    }
    machine.hold(previous, next)?;
    if let Err(error) = machine.start() {
        machine.release();
        return Err(error);
    }
    if let Err(error) = machine.applied(next) {
        machine.stop();
        return Err(error);
    }
    Ok(())
}

/// Keeps what is in force. Forgetting comes first: from that step on, nothing goes back.
pub fn keep(machine: &mut impl Guarded) {
    machine.release();
    machine.stop();
}

/// Puts the old arrangement back.
pub fn restore(machine: &mut impl Guarded) {
    machine.stop();
}
