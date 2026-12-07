use sweep::system::distro::{DistroFamily, family_from, parse_os_release};
use sweep::system::snapper::{parse_configs, parse_snapshots};

#[test]
fn ubuntu_fixture_maps_to_debian_family() {
    let release = parse_os_release("NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\n");
    assert_eq!(release.family(), DistroFamily::Debian);
    assert_eq!(family_from("ubuntu", "debian"), DistroFamily::Debian);
}

#[test]
fn fedora_fixture_maps_to_fedora_family() {
    let release = parse_os_release("NAME=\"Fedora Linux\"\nID=fedora\nID_LIKE=\"\"\n");
    assert_eq!(release.family(), DistroFamily::Fedora);
}

#[test]
fn opensuse_fixture_maps_to_suse_family() {
    let release = parse_os_release(
        "NAME=\"openSUSE Tumbleweed\"\nID=opensuse-tumbleweed\nID_LIKE=\"suse opensuse\"\n",
    );
    assert_eq!(release.family(), DistroFamily::Suse);
}

#[test]
fn distro_rules_exist_in_registry() {
    let ids = sweep::rules::registry()
        .iter()
        .map(|rule| rule.id())
        .collect::<Vec<_>>();
    assert!(ids.contains(&"apt-cache-clean"));
    assert!(ids.contains(&"dnf-cache-clean"));
    assert!(ids.contains(&"zypper-cache-clean"));
}

#[test]
fn snapper_csv_parsers_handle_headers_and_empty_lists() {
    assert_eq!(parse_configs("config,subvolume\nroot,/\n"), 1);
    assert_eq!(parse_configs("config,subvolume\n"), 0);
    assert_eq!(parse_snapshots("# Header\n1,single,current\n"), 1);
    assert_eq!(parse_snapshots("# Header\n"), 0);
}
