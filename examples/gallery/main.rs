//! Run with --capture <directory> for deterministic offscreen snapshots of every page.
use anyhow::{Context, Result};
use scraps_ui::prelude::*;
use std::{path::PathBuf, rc::Rc};
mod chrome;
#[path = "../window_demo/mod.rs"]
mod demo;
#[path = "../desk/mod.rs"]
mod desk;
mod pages;
mod studio;
mod verify;
use chrome::*;

const PAGES: [(&str, &str); 6] = [
    ("studio", "Playground"),
    ("surfaces", "Surfaces"),
    ("scene", "Scene 3D"),
    ("motion", "Motion"),
    ("editor", "Editor"),
    ("catalog", "Catalog"),
];
const WIDTH: u32 = 1200;
const HEIGHT: u32 = 780;
// Wayland compositors can legally offer a tile below the requested minimum.
fn compact(ui: &Ui) -> bool {
    ui.size.x < 810.
}
fn view(ui: &mut Ui) -> Element {
    let t = ui.theme();
    let page = ui.signal("page", 0usize);
    let active = page.get();
    let full = ui.signal("expand", false).get() && active == 0;
    let footer_visible = ui.size.y >= 540. && ui.size.x >= 520.;
    let tight = compact(ui) || ui.size.y < 540.;
    let body = match active {
        0 => studio::view(ui, full),
        1 => pages::surfaces(ui),
        2 => pages::scene(ui),
        3 => pages::motion(ui),
        4 => pages::editor(ui),
        _ => pages::catalog(ui),
    };
    col()
        .bg(t.bg)
        .child_if(!full, || header(ui, page, active))
        .child(
            body.flex_1()
                .key(format!("page/{active}"))
                .when(!full, |e| {
                    let margin = if tight {
                        10.
                    } else if ui.size.x > 1000. {
                        28.
                    } else {
                        16.
                    };
                    e.mx(margin)
                        .mt(if tight { 10. } else { 22. })
                        .mb(if footer_visible { 0. } else { 10. })
                }),
        )
        .child_if(!full && footer_visible, || footer(ui))
}

fn runtime(initial: usize, dark: bool) -> Runtime {
    let mut rt = Runtime::new(palette(dark), view);
    let page = rt.ui.signal("page", initial);
    let expand = rt.ui.signal("expand", false);
    demo::close_shortcut(&mut rt);
    rt.shortcut_once(move |key, mods, _editing, requests| {
        if let Key::Char(s) = key
            && mods.command()
            && !mods.alt
        {
            let request = match s.as_str() {
                "7" if !mods.shift => Some(Request::Custom("workbench".into())),
                "n" if !mods.shift => Some(Request::Custom("new-window".into())),
                "d" if mods.shift && page.peek() == 4 => Some(Request::Custom("detach".into())),
                _ => None,
            };
            if let Some(request) = request {
                requests.push(request);
                return true;
            }
        }
        if *key == Key::Escape && expand.peek() {
            expand.set(false);
            return true;
        }
        if let Key::Char(s) = key
            && mods.command()
            && let Ok(n) = s.parse::<usize>()
            && (1..=PAGES.len()).contains(&n)
        {
            page.set(n - 1);
            expand.set(false);
            return true;
        }
        false
    });
    rt.on_request(|ui, request| {
        let Request::Custom(command) = request else {
            return false;
        };
        let Some(owner) = ui.window_handle() else {
            return false;
        };
        let result = if command == "workbench" {
            desk::options()
                .and_then(|opts| desk::open(owner.manager(), opts, ui.theme, None, None, "en"))
                .map(|_| ())
        } else if command == "new-window" {
            let active = ui.signal("page", 0usize).peek();
            window_options().and_then(|o| {
                owner
                    .manager()
                    .open_runtime(o, runtime(active, ui.theme.bg.0[0] < 0.5))
                    .map(|_| ())
            })
        } else if command == "detach" {
            pages::files::detach_current(ui)
        } else if let Some(page) = command
            .strip_prefix("detach/")
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|i| *i < 3)
        {
            pages::files::detach(ui, page)
        } else {
            return false;
        };
        if let Err(e) = result {
            eprintln!("Gallery window operation failed: {e}");
        }
        true
    });
    rt
}
fn window_options() -> Result<WindowOptions> {
    let identity =
        AppIdentity::from_assets(include_str!("assets/app.scraps_ui.json"), |path| match path
            .to_str()
        {
            Some("icon.png") => Ok(include_bytes!("assets/icon.png").to_vec()),
            Some("icon.svg") => Ok(include_bytes!("assets/icon.svg").to_vec()),
            _ => anyhow::bail!("unknown bundled asset {}", path.display()),
        })?;
    let mut opts = identity.apply(WindowOptions::new(&identity.manifest.name, WIDTH, HEIGHT));
    opts.min_size = Some([220, 280]);
    Ok(opts)
}

fn main() -> Result<()> {
    let mut opts = window_options()?;
    let mut args = std::env::args().skip(1);
    let (mut capture, mut initial, mut dark, mut scale) = (None, 0, true, 1.);
    let mut only = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--workbench" => return desk::run(args),
            "--verify-tabs" => {
                return verify::run(args.next().context("missing directory")?.into(), opts);
            }
            "--windows" => return App::run_windows(demo::start),
            "--capture" => capture = Some(PathBuf::from(args.next().context("missing directory")?)),
            "--screenshot" => {
                opts.screenshot = Some(args.next().context("missing filename")?.into());
                opts.exit_after_frames = Some(6);
            }
            "--page" => {
                let id = args.next().context("missing page")?;
                initial = PAGES
                    .iter()
                    .position(|p| p.0 == id)
                    .context("unknown page")?;
                only = true;
            }
            "--light" => dark = false,
            "--size" => {
                let dims = args.next().context("missing size")?;
                let (w, h) = dims
                    .split_once('x')
                    .context("use a logical size such as 488x360")?;
                (opts.width, opts.height) = (w.parse()?, h.parse()?);
                anyhow::ensure!(
                    (1..=16384).contains(&opts.width) && (1..=16384).contains(&opts.height),
                    "invalid size"
                );
            }
            "--scale" => {
                scale = args
                    .next()
                    .context("missing scale")?
                    .parse::<f32>()?
                    .clamp(0.5, 4.)
            }
            "--export-icon" => {
                let icon = Image::svg(include_bytes!("assets/icon.svg"), Some((1024, 1024)))?;
                std::fs::write(args.next().context("missing path")?, icon.png()?)?;
                return Ok(());
            }
            "--help" => {
                println!(
                    "gallery [--workbench [OPTIONS] | --windows | --verify-tabs DIR] [--light] [--page studio|surfaces|scene|motion|editor|catalog] [--size WIDTHxHEIGHT] [--capture DIR [--scale FACTOR]] [--screenshot PNG]"
                );
                return Ok(());
            }
            _ if arg.starts_with("-psn_") => {}
            _ => anyhow::bail!("unrecognized option {arg}"),
        }
    }
    let rt = runtime(initial, dark);
    if let Some(path) = capture {
        std::fs::create_dir_all(&path)?;
        let mut host = Embedded::new(rt, scraps_ui::Renderer::headless()?)?;
        host.scale = scale;
        anyhow::ensure!(scale.is_finite(), "invalid scale");
        let w = (opts.width as f32 * scale).round() as u32;
        let h = (opts.height as f32 * scale).round() as u32;
        for (i, (id, _)) in PAGES.iter().enumerate() {
            if only && i != initial {
                continue;
            }
            host.runtime.ui.signal("page", 0usize).set(i);
            let time = (i * 4) as f64;
            host.texture_at(w, h, time)?;
            host.save(w, h, time + 1.5, path.join(format!("{id}.png")))?;
            println!("{id}  {:?}", host.runtime.stats);
        }
        return Ok(());
    }
    App::run_runtime(opts, rt)
}
#[test]
fn identity_matches_desktop_entry() -> Result<()> {
    let app = AppManifest::parse(include_str!("assets/app.scraps_ui.json"))?;
    let options = window_options()?;
    assert_eq!(options.app_id.as_deref(), Some(app.id.as_str()));
    assert_eq!(options.wm_class.as_deref(), Some(app.wm_class()));
    assert_eq!(options.title, app.name);
    assert_eq!(options.icon.unwrap().width(), 1024);
    Ok(())
}

#[cfg(test)]
mod tiles {
    use super::*;

    fn visible(rt: &Runtime, key: &str) {
        let r = rt.bounds(key).unwrap_or_else(|| panic!("missing {key}"));
        let size = rt.ui.size;
        assert!(
            r.x >= -0.1
                && r.y >= -0.1
                && r.w > 0.
                && r.h > 0.
                && r.right() <= size.x + 0.1
                && r.bottom() <= size.y + 0.1,
            "{key} has bounds {r:?} outside {size:?}"
        );
    }

    fn tick(rt: &mut Runtime) -> Result<()> {
        let seconds = rt.ui.signal("test-time", 0_f64).update(|t| {
            *t += 0.04;
            *t
        });
        rt.frame(rt.ui.size, rt.ui.scale, seconds)?;
        Ok(())
    }

    fn click(rt: &mut Runtime, key: &str) -> Result<()> {
        visible(rt, key);
        rt.click_key(key);
        tick(rt)?;
        Ok(())
    }

    #[test]
    fn tiled_window_keeps_controls_reachable() -> Result<()> {
        let mut rt = runtime(0, true);
        rt.frame(vec2(488., 360.), 2., 0.)?;
        for (id, _) in PAGES {
            visible(&rt, &format!("nav/{id}"));
        }
        click(&mut rt, "studio/settings")?;
        visible(&rt, "copy");
        visible(&rt, "swatch/4");
        click(&mut rt, "studio/back")?;
        click(&mut rt, "expand")?;
        assert!(rt.bounds("nav/catalog").is_none());
        rt.handle(Input::key(Key::Escape));
        tick(&mut rt)?;
        click(&mut rt, "nav/surfaces")?;
        click(&mut rt, "zoom/plasma")?;
        assert!(rt.bounds("zoom/orb").is_none());
        click(&mut rt, "zoom/plasma")?;
        click(&mut rt, "nav/scene")?;
        click(&mut rt, "scene/settings")?;
        visible(&rt, "mesh");
        click(&mut rt, "scene/back")?;
        click(&mut rt, "nav/motion")?;
        visible(&rt, "seek");
        click(&mut rt, "browse/motion")?;
        visible(&rt, "filter/motion");
        click(&mut rt, "back/motion")?;
        click(&mut rt, "nav/editor")?;
        click(&mut rt, "file/preview")?;
        visible(&rt, "markdown-preview");
        click(&mut rt, "file/preview")?;
        visible(&rt, "source/0");
        click(&mut rt, "nav/catalog")?;
        visible(&rt, "sample/colorpicker");
        click(&mut rt, "properties")?;
        visible(&rt, "search-props");
        click(&mut rt, "browse/catalog")?;
        click(&mut rt, "choose/aurora")?;
        assert!(rt.bounds("live/aurora").is_some());
        rt.frame(vec2(1200., 780.), 1., 3.)?;
        visible(&rt, "filter/catalog");
        assert!(rt.bounds("browse/catalog").is_none());
        Ok(())
    }

    #[test]
    fn workbench_is_reachable_without_the_footer() -> Result<()> {
        let mut rt = runtime(0, true);
        rt.frame(vec2(237., 360.), 2., 0.)?;
        visible(&rt, "brand-workbench");
        assert!(rt.click_key("brand-workbench"));
        assert_eq!(rt.requests(), [Request::Custom("workbench".into())]);
        rt.handle(Input::shortcut(
            Key::Char("7".into()),
            Modifiers {
                ctrl: true,
                ..Default::default()
            },
        ));
        assert_eq!(rt.requests(), [Request::Custom("workbench".into())]);
        Ok(())
    }

    #[test]
    fn compact_menu_and_shortcuts_work_after_resize() -> Result<()> {
        let mut rt = runtime(0, true);
        for (i, key) in [
            "pause",
            "effect",
            "scene/settings",
            "loop",
            "file/preview",
            "properties",
        ]
        .iter()
        .enumerate()
        {
            rt.handle(Input::shortcut(
                Key::Char((i + 1).to_string()),
                Modifiers {
                    ctrl: true,
                    ..Default::default()
                },
            ));
            rt.frame(vec2(320., 280.), 1.25, i as f64)?;
            visible(&rt, "page-menu");
            visible(&rt, key);
            rt.frame(vec2(232., 360.), 2., i as f64 + 0.15)?;
            visible(&rt, "page-menu");
            visible(&rt, key);
            rt.frame(vec2(960., 600.), 1., i as f64 + 0.25)?;
            visible(&rt, &format!("nav/{}", PAGES[i].0));
        }
        rt.frame(vec2(320., 280.), 2., 7.)?;
        assert!(rt.focus("page-menu"));
        rt.handle(Input::key(Key::Home));
        rt.frame(vec2(320., 280.), 2., 7.1)?;
        visible(&rt, "pause");
        Ok(())
    }
}
