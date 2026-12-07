// Osadza ikonę w pliku .exe (widoczna w Eksploratorze, na pasku zadań i w skrócie).
// Na innych systemach nic nie robi. Brak `rc.exe` nie przerywa budowania.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Splitscreen Workspace");
        res.set("FileDescription", "Splitscreen Workspace");
        if let Err(e) = res.compile() {
            println!("cargo:warning=nie udało się osadzić ikony w .exe: {e}");
        }
    }
}
