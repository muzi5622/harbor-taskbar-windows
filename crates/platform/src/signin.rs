//! Being started by the Task Scheduler as soon as the user signs in. The usual way, a value under `Run`, has to wait
//! until Explorer has started everything else that is in the list, which can take more than a minute.
use windows::core::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::TaskScheduler::*;
use windows::Win32::System::Variant::VARIANT;

fn folder() -> Result<ITaskFolder> {
    unsafe {
        // On a thread that has chosen already this changes nothing.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let none = VARIANT::default();
        s.Connect(&none, &none, &none, &none)?;
        s.GetFolder(&BSTR::from("\\"))
    }
}
fn user() -> String {
    let var = |k| std::env::var(k).unwrap_or_default();
    format!("{}\\{}", var("USERDOMAIN"), var("USERNAME"))
}
/// Two people on one computer each have their own.
fn named(app: &str) -> BSTR {
    BSTR::from(format!("{app} ({})", std::env::var("USERNAME").unwrap_or_default()))
}
fn xml(app: &str, user: &str, exe: &str, args: &str) -> String {
    let safe = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let (app, user, exe, args) = (safe(app), safe(user), safe(exe), safe(args));
    // Priority 4 is that of any program; without it, tasks run behind all others.
    format!(
        r#"<?xml version="1.0"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Starts {app} when you sign in</Description></RegistrationInfo>
  <Triggers><LogonTrigger><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>{args}</Arguments></Exec></Actions>
</Task>"#
    )
}

pub fn on(app: &str) -> bool {
    folder().and_then(|f| unsafe { f.GetTask(&named(app))?.Enabled() }).is_ok_and(|b| b.as_bool())
}
/// Needs no administrator, because it is only about the user who asks.
pub fn add(app: &str, exe: &str, args: &str) -> Result<()> {
    let none = VARIANT::default();
    let text = BSTR::from(xml(app, &user(), exe, args));
    unsafe { folder()?.RegisterTask(&named(app), &text, TASK_CREATE_OR_UPDATE.0, &none, &none, TASK_LOGON_INTERACTIVE_TOKEN, &none).map(|_| ()) }
}
pub fn remove(app: &str) {
    if let Ok(f) = folder() {
        let _ = unsafe { f.DeleteTask(&named(app), 0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_cannot_break_the_description() {
        let x = xml("A", r"PC\me", r"C:\R&D <1>\a.exe", "--signin");
        assert!(x.contains(r"<Command>C:\R&amp;D &lt;1&gt;\a.exe</Command>"));
    }
    /// Leaves nothing behind, but it does write to the Task Scheduler.
    #[test]
    #[ignore]
    fn windows_takes_it() {
        let name = "Harbor test";
        add(name, r"C:\Windows\System32\cmd.exe", "/c exit").unwrap();
        assert!(on(name));
        remove(name);
        assert!(!on(name));
    }
}
