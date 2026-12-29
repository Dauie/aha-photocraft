#![cfg(not(target_arch = "wasm32"))]
//! The saved agent preferences and launcher flag remain readable, but neither starts Chroma's
//! agent listener. The shared link, switch and Agents page have their own craft-automation tests.

use super::open_preferences;
use super::tests::app_with_store;
use crate::PhotocraftApp;
use craft::automation::agents::{AgentLink, AgentSettings, AgentSwitch};
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// One upkeep pass.
fn tick(app: &mut PhotocraftApp, ctx: &egui::Context) {
    super::save::tick(app, ctx, Instant::now());
}

/// An app whose agent link keeps its files in a fresh folder, with `switch` as the launcher's
/// switch. The policy it installs refuses commands, names a folder `/missing` as not used, and
/// records the settings it was asked for.
fn linked_app(switch: AgentSwitch) -> (Box<PhotocraftApp>, tempfile::TempDir, Arc<Mutex<Vec<AgentSettings>>>) {
    let (mut app, _) = app_with_store();
    let dir = tempfile::tempdir().unwrap();
    app.services.agent_link = Some(link_over(dir.path()));
    app.services.agent_switch = Some(switch);
    let asked: Arc<Mutex<Vec<AgentSettings>>> = Arc::default();
    let seen = asked.clone();
    app.services.agent_automation = Some(Box::new(move |settings: &AgentSettings| {
        seen.lock().unwrap().push(settings.clone());
        let services = crate::AutomationServices {
            command: Some(Box::new(|_, _| Err(photocraft_engine::EngineError::Other("policy".into())))),
            authorize: Some(|_, _| Ok(())),
            ..Default::default()
        };
        (services, (settings.read_root == "/missing").then(|| "Automation Read Folder is not used".to_string()))
    }));
    (app, dir, asked)
}

/// A link over `dir` whose file work runs inside each upkeep pass, so a check reads its result at once.
fn link_over(dir: &std::path::Path) -> AgentLink {
    AgentLink::new(Some(dir.to_path_buf()), "PhotoCraft test").jobs(Arc::new(craft::host::InlineJobs))
}

/// The link exists in these fixtures so a false pass cannot come from omitting the desktop service.
fn assert_link_off(app: &PhotocraftApp) {
    let status = app.services.agent_link.as_ref().expect("the test installed an agent link").status();
    assert!(status.port.is_none() && !status.starting && status.problem.is_none(), "no listener, not even a failed start: {status:?}");
    assert!(app.control.is_none(), "no control channel");
    assert!(app.services.automation_command.is_none(), "no agent command policy");
    assert!(app.session.automation_gate.is_none(), "no gate for actions recorded by agents");
}

#[test]
fn saved_agent_preferences_do_not_start_the_link_or_install_a_policy() {
    let (mut app, _dir, asked) = linked_app(AgentSwitch::fixed(false, false));
    let ctx = egui::Context::default();
    tick(&mut app, &ctx);
    tick(&mut app, &ctx);
    assert_link_off(&app);
    assert!(asked.lock().unwrap().is_empty());

    app.run("prefs.set", json!({"values": {"integrations.controlPort": 7878, "integrations.connectAgents": true, "integrations.readRoot": "/work"}}))
        .unwrap();
    tick(&mut app, &ctx);
    let integrations = &app.session.prefs().integrations;
    assert!(integrations.connect_agents);
    assert_eq!(integrations.agents.control_port, 7878);
    assert_eq!(integrations.agents.read_root, "/work");
    assert_link_off(&app);
    assert!(asked.lock().unwrap().is_empty(), "the stored folder is not granted to a policy");

    app.run("prefs.set", json!({"values": {"performance.historyStates": 12}})).unwrap();
    tick(&mut app, &ctx);
    assert_eq!(app.run("prefs.get", json!({"path": "performance.historyStates"})).unwrap(), json!(12));
    assert_link_off(&app);
    assert!(asked.lock().unwrap().is_empty(), "an unrelated preference does not start the link or install a policy");

    // The read root can still be stored. It neither grants access nor produces a failed-start warning.
    app.run("prefs.set", json!({"values": {"integrations.readRoot": "/missing"}})).unwrap();
    tick(&mut app, &ctx);
    assert_eq!(app.session.prefs().integrations.agents.read_root, "/missing");
    assert_link_off(&app);
    assert!(asked.lock().unwrap().is_empty());
    let inspected = crate::control::inspect(&app, &ctx);
    assert_eq!(inspected["agentLink"]["port"], Value::Null);
    assert_eq!(inspected["agentLink"]["mcpFlag"], json!(false));

    app.run("prefs.set", json!({"values": {"integrations.connectAgents": false}})).unwrap();
    tick(&mut app, &ctx);
    assert!(!app.session.prefs().integrations.connect_agents);
    assert_link_off(&app);
    assert!(asked.lock().unwrap().is_empty());
}

#[test]
fn with_the_flag_the_launcher_switch_does_not_start_the_agent_link() {
    let (mut app, _dir, asked) = linked_app(AgentSwitch::fixed(true, false));
    app.run("prefs.set", json!({"values": {"integrations.controlPort": 7878, "integrations.connectAgents": true}})).unwrap();
    assert_eq!(app.session.prefs().integrations.agents.control_port, 7878);
    assert!(app.session.prefs().integrations.connect_agents);
    let ctx = egui::Context::default();
    tick(&mut app, &ctx);
    assert_link_off(&app);
    app.services.agent_switch = Some(AgentSwitch::fixed(true, true));
    tick(&mut app, &ctx);
    assert_link_off(&app);
    assert_eq!(crate::control::inspect(&app, &ctx)["agentLink"]["launcher"], json!(true));
    tick(&mut app, &ctx);
    assert_link_off(&app);
    assert!(asked.lock().unwrap().is_empty(), "another upkeep pass still installs no policy");
    app.services.agent_switch = Some(AgentSwitch::fixed(true, false));
    tick(&mut app, &ctx);
    assert_link_off(&app);
    assert!(asked.lock().unwrap().is_empty());
}

#[test]
fn without_the_flag_neither_the_launcher_switch_nor_a_saved_port_starts_the_link() {
    let (mut app, _dir, asked) = linked_app(AgentSwitch::fixed(false, true));
    let ctx = egui::Context::default();
    tick(&mut app, &ctx);
    assert_link_off(&app);
    app.run("prefs.set", json!({"values": {"integrations.controlPort": 7878, "integrations.connectAgents": true}})).unwrap();
    tick(&mut app, &ctx);
    tick(&mut app, &ctx);
    assert_eq!(app.session.prefs().integrations.agents.control_port, 7878);
    assert!(app.session.prefs().integrations.connect_agents);
    assert_link_off(&app);
    assert!(asked.lock().unwrap().is_empty());
}

#[test]
fn agent_choices_and_paths_validate_through_prefs_set() {
    let (mut app, _) = app_with_store();
    for v in ["launch", "headless", "error"] {
        app.run("prefs.set", json!({"values": {"integrations.whenAppClosed": v}})).unwrap();
        assert_eq!(app.session.prefs().integrations.agents.when_app_closed.name(), v);
    }
    assert!(app.run("prefs.set", json!({"values": {"integrations.whenAppClosed": "sometimes"}})).is_err());
    assert!(app.run("prefs.set", json!({"values": {"integrations.controlPort": 70000}})).is_err());
    app.run("prefs.set", json!({"values": {"integrations.writeRoot": "/tmp/out"}})).unwrap();
    assert_eq!(app.session.prefs().integrations.agents.write_root, "/tmp/out");
}

// ---- Let Agents Connect (#18201) ---------------------------------------------------------------

/// A Preferences window on AI Integrations over an app whose agent link keeps its files in `dir`,
/// with `switch` as the launcher's switch.
fn agents_page(
    files: &Arc<craft::settings::testing::MemoryFiles>,
    dir: &std::path::Path,
    switch: AgentSwitch,
) -> egui_kittest::Harness<'static, Box<PhotocraftApp>> {
    let dir = dir.to_path_buf();
    super::tests::prefs_harness(files, "integrations", egui::vec2(1280.0, 800.0), move |app| {
        app.services.agent_link = Some(link_over(&dir));
        app.services.agent_switch = Some(switch);
        app.services.agent_automation = Some(Box::new(|_: &AgentSettings| (crate::AutomationServices::default(), None)));
    })
}

/// The Let Agents Connect checkbox, if the page shows it.
fn connect_box<'a>(h: &'a egui_kittest::Harness<'static, Box<PhotocraftApp>>) -> Option<egui_kittest::Node<'a>> {
    h.query_all_by_label("Let Agents Connect").find(|n| n.accesskit_node().role() == Role::CheckBox)
}

fn checked(h: &egui_kittest::Harness<'static, Box<PhotocraftApp>>) -> bool {
    connect_box(h).and_then(|n| n.accesskit_node().toggled()) == Some(egui::accesskit::Toggled::True)
}

fn click_preferences_ok(h: &egui_kittest::Harness<'static, Box<PhotocraftApp>>) {
    let prefs = h.get_by_role_and_label(Role::Dialog, "Preferences");
    let mut buttons = prefs.query_all_by_role_and_label(Role::Button, "OK");
    let ok = buttons.next().expect("Preferences has an OK button");
    assert!(buttons.next().is_none(), "Preferences has only one OK button");
    ok.click();
}

/// Without the AI-MCP flag the Preferences checkbox still edits the saved value, not the listener.
#[test]
fn let_agents_connect_saves_the_preference_without_starting_the_link() {
    let (_, files) = super::tests::app_with_store();
    let dir = tempfile::tempdir().unwrap();
    let mut h = agents_page(&files, dir.path(), AgentSwitch::fixed(false, false));
    assert!(connect_box(&h).is_some(), "the page offers Let Agents Connect");
    assert!(!checked(&h), "off on a fresh install");
    assert!(!h.state().session.prefs().integrations.connect_agents);
    h.run_steps(2);
    assert_link_off(h.state());

    connect_box(&h).unwrap().click();
    h.run_steps(2);
    assert!(checked(&h));
    assert!(!h.state().session.prefs().integrations.connect_agents, "only the draft changes before OK");
    assert_link_off(h.state());
    click_preferences_ok(&h);
    h.run_steps(1);
    assert!(h.state().session.prefs().integrations.connect_agents, "OK saves the preference");
    h.run_steps(4);
    assert_link_off(h.state());

    open_preferences(h.state_mut(), "integrations");
    h.run_steps(4);
    assert!(checked(&h), "the box shows the saved consent");
    connect_box(&h).unwrap().click();
    h.run_steps(2);
    click_preferences_ok(&h);
    h.run_steps(4);
    assert!(!h.state().session.prefs().integrations.connect_agents);
    assert_link_off(h.state());
}

/// The AI-MCP flag still hides the legacy checkbox. The launcher's switch cannot start Chroma's link.
#[test]
fn with_the_flag_the_page_has_no_let_agents_connect_box() {
    let (_, files) = super::tests::app_with_store();
    let dir = tempfile::tempdir().unwrap();
    let mut h = agents_page(&files, dir.path(), AgentSwitch::fixed(true, false));
    assert!(connect_box(&h).is_none(), "the flag hides the legacy checkbox");
    assert!(h.query_by_label("Let Agents Connect").is_none());
    h.run_steps(2);
    assert_link_off(h.state());
    h.state_mut().services.agent_switch = Some(AgentSwitch::fixed(true, true));
    h.run_steps(4);
    assert!(h.query_by_label("Let Agents Connect").is_none(), "changing the switch does not bring back the checkbox");
    assert_link_off(h.state());
}

/// Neither state of the checkbox reports a failed start: Chroma never tries to start the listener.
#[test]
fn let_agents_connect_does_not_report_a_failed_start() {
    let (_, files) = super::tests::app_with_store();
    let dir = tempfile::tempdir().unwrap();
    let refused = "Allow Agent Control is off";
    let mut h = agents_page(&files, dir.path(), AgentSwitch::fixed(false, false));
    h.state_mut().run("prefs.set", json!({"values": {"integrations.allowAgentControl": false}})).unwrap();
    h.run_steps(4);
    assert_link_off(h.state());
    assert!(h.query_by_label_contains(refused).is_none(), "the box is off: no failed-start message");

    // Saved on with Allow Agent Control off: the window still loads both preferences.
    let link_dir = dir.path().to_path_buf();
    let mut h = super::tests::prefs_harness(&files, "integrations", egui::vec2(1280.0, 800.0), move |app| {
        app.services.agent_link = Some(link_over(&link_dir));
        app.services.agent_switch = Some(AgentSwitch::fixed(false, false));
        app.services.agent_automation = Some(Box::new(|_: &AgentSettings| (crate::AutomationServices::default(), None)));
        app.run("prefs.set", json!({"values": {"integrations.allowAgentControl": false, "integrations.connectAgents": true}})).unwrap();
    });
    h.run_steps(4);
    assert!(checked(&h));
    assert!(h.state().session.prefs().integrations.connect_agents);
    assert_eq!(h.state_mut().run("prefs.get", json!({"path": "integrations.allowAgentControl"})).unwrap(), json!(false));
    assert_link_off(h.state());
    assert!(h.query_by_label_contains(refused).is_none(), "no attempted start, so no start-failure notice");
}
