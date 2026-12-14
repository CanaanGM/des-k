use super::*;

#[test]
fn a_description_that_is_a_file_name_loses_its_exe_so_it_reads_as_the_app() {
    assert_eq!(without_exe("Notepad.exe"), "Notepad");
    assert_eq!(without_exe("PAINT.EXE"), "PAINT");
    assert_eq!(without_exe("Microsoft Edge"), "Microsoft Edge");
    assert_eq!(without_exe("Flexe"), "Flexe");
    assert_eq!(without_exe(".exe"), "");
    assert_eq!(without_exe("Ünï"), "Ünï");
}

#[test]
#[ignore]
fn a_hidden_store_apps_name_comes_from_its_lowercased_app_id_since_it_is_suspended() {
    assert_eq!(store_name("microsoft.windowscalculator_8wekyb3d8bbwe!app").as_deref(), Some("Windows Calculator"));
    assert_eq!(store_name("no.such.package_0000000000000!app"), None);
    assert_eq!(store_name("notepad.exe"), None);
}
