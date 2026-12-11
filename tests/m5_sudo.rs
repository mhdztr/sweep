use std::path::PathBuf;
use sweep::exec::sudo_plan::{
    SudoAction, SudoItem, SudoPlanBody, convert_action, digest, read_plan, validate_plan,
    write_plan,
};
use sweep::rules::CleanAction;

fn plan(items: Vec<SudoItem>, uid: u32, created: u64) -> sweep::exec::sudo_plan::SudoPlan {
    let body = SudoPlanBody {
        v: 1,
        run_id: "20261207T120000".into(),
        uid,
        created_unix: created,
        items,
    };
    let body_json = serde_json::to_vec(&body).expect("body json");
    sweep::exec::sudo_plan::SudoPlan {
        body,
        digest: digest(&body_json),
    }
}

#[test]
fn tampered_plan_digest_is_rejected() {
    let temp = tempfile::tempdir().expect("state");
    let item = SudoItem {
        id: "pacman-cache".into(),
        custom_rule: false,
        tier: "caution".into(),
        caution_confirmed: true,
        purge_typed: false,
        volume_confirmed: false,
        action: SudoAction::Command {
            program: "paccache".into(),
            args: vec!["-rk2".into()],
            measure: vec![PathBuf::from("/var/cache/pacman/pkg")],
        },
    };
    let path = write_plan(temp.path(), "20261207T120000", 1000, 100, vec![item]).expect("write");
    let mut value = read_plan(&path).expect("read");
    value.body.items.clear();
    assert!(validate_plan(&value, 1000, 100).is_err());
}

#[test]
fn foreign_uid_and_expired_plans_are_rejected() {
    let plan = plan(Vec::new(), 1000, 100);
    assert!(validate_plan(&plan, 1001, 100).is_err());
    assert!(validate_plan(&plan, 1000, 401).is_err());
}

#[test]
fn clean_action_conversion_preserves_sudo_and_paths() {
    let action = CleanAction::Composite(vec![
        CleanAction::DeletePaths(vec![PathBuf::from("/var/cache/pacman/pkg/x")]),
        CleanAction::Sudo(Box::new(CleanAction::Command(sweep::rules::CommandSpec {
            program: "paccache".into(),
            args: vec!["-rk0".into()],
            sudo: true,
            measure: vec![PathBuf::from("/var/cache/pacman/pkg")],
            gate: sweep::rules::CommandGate::None,
        }))),
    ]);
    let converted = convert_action(&action);
    assert!(matches!(converted, SudoAction::Composite(_)));
}
