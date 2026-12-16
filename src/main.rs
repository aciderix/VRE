use std::{
    env, fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use vre::{Error, Result, Settings};
fn main() {
    match cli() {
        Ok(v) => println!("{v}"),
        Err(e) => {
            eprintln!("{}", serde_json::json!({"error":e.to_string()}));
            std::process::exit(1)
        }
    }
}
fn cli() -> Result<serde_json::Value> {
    let a: Vec<_> = env::args().skip(1).collect();
    let cfg = |video: &str, args: &[String]| -> Result<Settings> {
        match args {
            [] => Ok(Settings::default()),
            [p] => {
                if fs::metadata(p)?.len() > 65536 {
                    return Err(Error::Invalid("settings >64 KiB".into()));
                }
                vre::settings_from_json(Path::new(video), &fs::read(p)?)
            }
            _ => Err(Error::Invalid("expected one settings file".into())),
        }
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let signal = cancel.clone();
    ctrlc::set_handler(move || signal.store(true, Ordering::Relaxed))
        .map_err(|e| Error::Invalid(e.to_string()))?;
    let device = |s: &str| match s {
        "cpu" => Ok(vre::Device::Cpu),
        "cuda" => Ok(vre::Device::Cuda),
        _ => Err(Error::Invalid("expected cpu or cuda".into())),
    };
    let study = |p: &str| -> Result<vre::components::Study> {
        if fs::metadata(p)?.len() > 131072 {
            return Err(Error::Invalid("study >128 KiB".into()));
        }
        Ok(serde_json::from_slice(&fs::read(p)?)?)
    };
    use vre::components::volume::facets::bind;
    match a.as_slice() {
        [op, sculpt, fit, facets, config, out] if op == "bind" => {
            if fs::metadata(config)?.len() > 4096 {
                return Err(Error::Invalid("binding plan >4 KiB".into()));
            }
            let job = serde_json::from_slice(&fs::read(config)?)?;
            bind::build(
                Path::new(sculpt),
                Path::new(fit),
                Path::new(facets),
                &job,
                Path::new(out),
                &cancel,
            )
        }
        [op, dir, id] if op == "anchor" => bind::anchor(Path::new(dir), id),
        [op, fit, dir, out] if op == "morph" => {
            bind::morph(Path::new(fit), Path::new(dir), Path::new(out), &cancel)
        }
        [op, parent, sculpt, config, out] if op == "facets" => {
            if fs::metadata(config)?.len() > 16384 {
                return Err(Error::Invalid("facet plan >16 KiB".into()));
            }
            let job = serde_json::from_slice(&fs::read(config)?)?;
            vre::components::volume::facets::build(
                Path::new(parent),
                Path::new(sculpt),
                &job,
                Path::new(out),
                &cancel,
            )
        }
        [op, dir, id] if op == "strand" => {
            vre::components::volume::facets::strand(Path::new(dir), id)
        }
        [op, sculpt, layer, config, out] if op == "fit" => {
            if fs::metadata(config)?.len() > 4096 {
                return Err(Error::Invalid("fit settings >4 KiB".into()));
            }
            let job = serde_json::from_slice(&fs::read(config)?)?;
            vre::components::volume::fit::fit(
                Path::new(sculpt),
                Path::new(layer),
                &job,
                Path::new(out),
                &cancel,
            )
        }
        [op, dir, id] if op == "detail" => vre::components::volume::detail(Path::new(dir), id),
        [op, parent, sculpt, config, out] if op == "filigree" => {
            if fs::metadata(config)?.len() > 65536 {
                return Err(Error::Invalid("filigree settings >64 KiB".into()));
            }
            let job = serde_json::from_slice(&fs::read(config)?)?;
            vre::components::volume::filigree(
                Path::new(parent),
                Path::new(sculpt),
                &job,
                Path::new(out),
                &cancel,
            )
        }
        [op, parent, assembly, traces, out] if op == "interpret" => {
            vre::components::volume::interpret(
                Path::new(parent),
                Path::new(assembly),
                Path::new(traces),
                Path::new(out),
                &cancel,
            )
        }
        [op, dir, out] if op == "overlap" => {
            vre::components::volume::overlap(Path::new(dir), Path::new(out), &cancel)
        }
        [op, dir, id] if op == "feature" => vre::components::volume::feature(Path::new(dir), id),
        [op, dir, id] if op == "piece" => vre::components::volume::piece(Path::new(dir), id),
        [op, parent, assembly, config, out] if op == "sculpt" || op == "trace" => {
            if fs::metadata(config)?.len() > 262144 {
                return Err(Error::Invalid("sculpt settings >256 KiB".into()));
            }
            let job = serde_json::from_slice(&fs::read(config)?)?;
            let operation = if op == "trace" {
                vre::components::volume::trace
            } else {
                vre::components::volume::sculpt
            };
            operation(
                Path::new(parent),
                Path::new(assembly),
                &job,
                Path::new(out),
                &cancel,
            )
        }
        [op, parent, assembly, config, out] if op == "volume" => {
            if fs::metadata(config)?.len() > 4096 {
                return Err(Error::Invalid("volume settings >4 KiB".into()));
            }
            let job = serde_json::from_slice(&fs::read(config)?)?;
            vre::components::volume::build(
                Path::new(parent),
                Path::new(assembly),
                &job,
                Path::new(out),
                &cancel,
            )
        }
        [op, parent, old, new] if op == "compare" => {
            vre::components::compare(Path::new(parent), Path::new(old), Path::new(new), &cancel)
        }
        [op, parent, config] if op == "patterns" => {
            vre::components::patterns(Path::new(parent), &study(config)?, &cancel)
        }
        [op, p, config, out, mode] if op == "refine" => {
            let dev = if mode == "cached" {
                None
            } else {
                Some(device(mode)?)
            };
            vre::components::refine(Path::new(p), &study(config)?, Path::new(out), dev, &cancel)
        }
        [op, p, recipe, out, mode] if op == "components" => {
            let mode = if mode == "cached" {
                None
            } else {
                Some(device(mode)?)
            };
            if fs::metadata(recipe)?.len() > 131072 {
                return Err(Error::Invalid("component recipe >128 KiB".into()));
            }
            let job = serde_json::from_slice(&fs::read(recipe)?)?;
            vre::components::build(Path::new(p), &job, Path::new(out), mode, &cancel)
        }

        [op, p, b, out, backend] if op == "sharpen" => vre::sharpen(
            Path::new(p),
            Path::new(b),
            Path::new(out),
            device(backend)?,
            &cancel,
        ),
        [op, p, b, out] if op == "tsdf" => {
            vre::tsdf(Path::new(p), Path::new(b), Path::new(out), &cancel)
        }
        [op, p, b, out] if op == "fuse" => {
            vre::fuse(Path::new(p), Path::new(b), Path::new(out), &cancel)
        }
        [op, p, out, backend, args @ ..] if op == "depth" => {
            let device = device(backend)?;
            vre::predict(
                Path::new(p),
                Path::new(out),
                &cfg(p, args)?,
                device,
                &cancel,
            )
        }
        [op, p, degrees, args @ ..] if op == "calibrate" => vre::calibrate(
            Path::new(p),
            &cfg(p, args)?,
            degrees
                .parse()
                .map_err(|_| Error::Invalid("expected degrees".into()))?,
            &cancel,
        ),
        [op, p, f, x, y] if op == "point" => {
            let num = |s: &str| {
                s.parse::<usize>()
                    .map_err(|_| Error::Invalid("expected unsigned frame x y".into()))
            };
            vre::point(Path::new(p), num(f)?, num(x)?, num(y)?)
        }
        [op, p] if op == "audit" => vre::components::audit(Path::new(p), &cancel),
        [op, p] if op == "inspect" => vre::inspect(Path::new(p)),
        [op, p, args @ ..] if op == "plan" => vre::plan(Path::new(p), &cfg(p, args)?),
        [op, p, out, args @ ..] if op == "reconstruct" => {
            vre::reconstruct(Path::new(p), Path::new(out), &cfg(p, args)?, &cancel)
        }
        [] | [_] if a.is_empty() || a[0] == "--help" => Ok(
            serde_json::json!({"commands":["bind SCULPT FIT FACETS PLAN NEW_DIR","anchor BINDING ID","morph FIT BINDING NEW_DIR","facets PROJECT SCULPT PLAN NEW_DIR","strand FACETS ID","fit SCULPT LAYER PLAN NEW_DIR","filigree PROJECT SCULPT PLAN NEW_DIR","detail LAYER ID","interpret PROJECT ASSEMBLY TRACES NEW_DIR","trace PROJECT ASSEMBLY STUDY NEW_DIR","feature TRACES ID","overlap SCULPT NEW_DIR","piece CONTROL ID","sculpt PROJECT ASSEMBLY STUDY NEW_DIR","volume PROJECT ASSEMBLY SETTINGS NEW_DIR","compare PROJECT BEFORE AFTER","refine PROJECT STUDY NEW_DIR cached|cpu|cuda","patterns PROJECT STUDY","audit ASSEMBLY","components PROJECT RECIPE NEW_DIR cached|cpu|cuda","tsdf VIDEO DEPTH_DIR NEW_DIR","sharpen VIDEO DEPTH_DIR NEW_DIR cpu|cuda","fuse VIDEO DEPTH_DIR NEW_DIR","depth VIDEO NEW_DIR cpu|cuda [CONFIG.json]","calibrate VIDEO DEGREES [CONFIG.json]","plan VIDEO [CONFIG.json]","reconstruct VIDEO NEW_DIR [CONFIG.json]","inspect DIR","point DIR FRAME X Y"],"defaults":Settings::default(),"guide":"docs/binding.md"}),
        ),
        _ => Err(Error::Invalid("see vre --help".into())),
    }
}
