//! Installs and starts real games. Not part of the normal tests: they download several hundred MB.
//!   RUNYX_ROOT=/tmp/x RUNYX_RES=<resources> RUNYX_KIND=forge RUNYX_MC=26.3 cargo test --lib real_loader -- --ignored --nocapture
use crate::{catalog, install, launch, loaders, profiles};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn env(k: &str) -> String {
    std::env::var(k).unwrap_or_default()
}

#[tokio::test]
#[ignore]
async fn real_loader() {
    let (root, res, kind, mc) = (env("RUNYX_ROOT"), PathBuf::from(env("RUNYX_RES")), env("RUNYX_KIND"), env("RUNYX_MC"));
    let mut settings = crate::settings::Settings::default();
    settings.game_dir = root.clone();
    settings.memory_mb = 2048;
    settings.width = 854;
    settings.height = 480;
    let cat: catalog::Catalog = serde_json::from_str(&std::fs::read_to_string(res.join("catalog.json")).unwrap()).unwrap();
    let mut entry = cat.entry(&mc).unwrap().clone();
    let v = loaders::resolve(&kind, &mc, &entry.loader).await.unwrap();
    let Some(v) = v else {
        println!("REAL {kind} {mc}: not supported by the loader");
        return;
    };
    println!("REAL {kind} {mc}: version {} stable={}", v.version, v.stable);
    entry.loader = v.version.clone();
    let profile = profiles::Profile {
        id: format!("t-{kind}-{mc}"), name: "Test".into(), client: "mlb".into(), minecraft: mc.clone(), loader_kind: kind.clone(),
        loader: Some(v.version.clone()), own_fabric_api: false, pack: None, color: 0, created: String::new(), last_played: None,
        launch: Default::default(), performance: Some(true),
    };
    let phases = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let p2 = phases.clone();
    let host = Arc::new(install::Host {
        resources: res,
        progress: Box::new(move |p| {
            let mut l = p2.lock().unwrap();
            if l.last() != Some(&p.phase) { l.push(p.phase); }
        }),
    });
    let t = Instant::now();
    install::install(host.clone(), settings.clone(), entry.clone(), profile.clone(), false, Arc::new(AtomicBool::new(false))).await.expect("install");
    println!("REAL {kind} {mc}: installed in {:.0}s, phases {:?}", t.elapsed().as_secs_f32(), phases.lock().unwrap());
    let st = install::check(&settings, &entry, &profile);
    assert_eq!(st.status, "ready", "{:?}", st.problems);
    // a second installation must change nothing and be quick
    let t = Instant::now();
    install::install(host, settings.clone(), entry.clone(), profile.clone(), false, Arc::new(AtomicBool::new(false))).await.expect("second install");
    println!("REAL {kind} {mc}: second installation {:.0}s", t.elapsed().as_secs_f32());
    let session = crate::auth::dev_offline_session().expect("MLB_LAUNCHER_DEV_OFFLINE");
    let p = launch::prepare(&settings, &entry, &profile, &session).await.expect("prepare");
    let inst = p.cwd.clone();
    let mods: Vec<String> = std::fs::read_dir(inst.join("mods")).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    println!("REAL {kind} {mc}: mods {mods:?}");
    let _ = std::fs::write(inst.join("options.txt"), "onboardAccessibility:false\nsoundCategory_master:0.0\n");
    let out = std::fs::File::create(inst.join("stdout.log")).unwrap();
    let mut child = std::process::Command::new(&p.java).args(&p.args).current_dir(&p.cwd).stdout(out.try_clone().unwrap()).stderr(out).spawn().expect("java");
    let t = Instant::now();
    let mut ok = false;
    // the atlases are built last, right before the main menu
    while t.elapsed() < Duration::from_secs(240) {
        std::thread::sleep(Duration::from_secs(2));
        let text = std::fs::read_to_string(inst.join("logs/latest.log")).unwrap_or_default();
        if text.contains("textures/atlas/gui.png-atlas") {
            std::thread::sleep(Duration::from_secs(12));
            ok = child.try_wait().unwrap().is_none();
            break;
        }
        if child.try_wait().unwrap().is_some() {
            break;
        }
    }
    println!("REAL {kind} {mc}: main menu reached = {ok} after {:.0}s", t.elapsed().as_secs_f32());
    let shot = std::process::Command::new("import").args(["-window", "root", &format!("{root}/shot-{kind}-{mc}.png")]).status();
    println!("REAL shot {shot:?}");
    let _ = child.kill();
    let _ = child.wait();
    assert!(ok, "the game did not reach the main menu, see {}", inst.join("logs/latest.log").display());
}
