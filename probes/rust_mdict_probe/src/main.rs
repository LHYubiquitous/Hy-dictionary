use mdictlib::{
    ChecksumPolicy, Error as MdictError, KeyIndexOptions, KeyIndexRejection, Limits, MddBuilder,
    MddFile, MdxBuilder, MdxFile, OpenOptions,
};
use std::collections::HashSet;
use std::error::Error;
use std::fs::File;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RedirectOutcome {
    Resolved,
    Missing,
    Cycle,
    DepthExceeded,
    Malformed,
}

fn resolve_redirect(
    dictionary: &MdxFile,
    start: &str,
    max_hops: usize,
) -> Result<RedirectOutcome, MdictError> {
    let mut current = start.to_owned();
    let mut visited = HashSet::new();
    for hops in 0..=max_hops {
        if !visited.insert(current.clone()) {
            return Ok(RedirectOutcome::Cycle);
        }
        let Some(entry) = dictionary.lookup(&current)? else {
            return Ok(RedirectOutcome::Missing);
        };
        let text = entry.text().trim();
        let Some(target) = text.strip_prefix("@@@LINK=") else {
            return Ok(RedirectOutcome::Resolved);
        };
        let target = target.trim();
        if target.is_empty() {
            return Ok(RedirectOutcome::Malformed);
        }
        if hops == max_hops {
            return Ok(RedirectOutcome::DepthExceeded);
        }
        current = target.to_owned();
    }
    Ok(RedirectOutcome::DepthExceeded)
}

fn synthetic_checks(scratch: &PathBuf) -> Result<(), Box<dyn Error>> {
    let mut builder = MdxBuilder::new();
    builder.add_entry("alpha", "A")?;
    builder.add_entry("beta", &"B".repeat(4096))?;
    builder.add_entry("redirect-start", "@@@LINK=redirect-target")?;
    builder.add_entry("redirect-target", "Synthetic target")?;
    builder.add_entry("cycle-a", "@@@LINK=cycle-b")?;
    builder.add_entry("cycle-b", "@@@LINK=cycle-a")?;
    builder.add_entry("missing-link", "@@@LINK=absent")?;
    builder.add_entry("malformed-link", "@@@LINK=")?;
    for hop in 0..10 {
        builder.add_entry(
            &format!("chain-{hop}"),
            &format!("@@@LINK=chain-{}", hop + 1),
        )?;
    }
    builder.add_entry("chain-10", "Synthetic endpoint")?;
    let mut bytes = Vec::new();
    builder.finish(&mut bytes)?;
    let source = scratch.join("synthetic_source.mdx");
    let sidecar = scratch.join("synthetic_index.aaidx");
    std::fs::write(&source, &bytes)?;
    let options = OpenOptions::new().with_checksum_policy(ChecksumPolicy::Verify);
    let dictionary = MdxFile::open_with_options(&source, &options)?;
    let redirects_correct = [
        ("redirect-start", RedirectOutcome::Resolved),
        ("cycle-a", RedirectOutcome::Cycle),
        ("missing-link", RedirectOutcome::Missing),
        ("malformed-link", RedirectOutcome::Malformed),
        ("chain-0", RedirectOutcome::DepthExceeded),
    ]
    .into_iter()
    .all(|(key, expected)| {
        matches!(resolve_redirect(&dictionary, key, 8), Ok(actual) if actual == expected)
    });
    let index_options = KeyIndexOptions::new().with_scratch_directory(scratch);
    let build = dictionary.build_key_index_to_path(&sidecar, &index_options, || false)?;
    File::options()
        .append(true)
        .open(&source)?
        .write_all(&[0])?;
    let source_change_rejected = matches!(
        dictionary.open_key_index(&sidecar, &build.source_identity(), &index_options),
        Err(MdictError::KeyIndexRejected(
            KeyIndexRejection::SourceLengthMismatch { .. }
        ))
    );
    drop(dictionary);
    std::fs::remove_file(&sidecar)?;
    std::fs::remove_file(&source)?;

    let corrupt = scratch.join("synthetic_corrupt_record.mdx");
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    std::fs::write(&corrupt, &bytes)?;
    let corrupt_record_rejected = match MdxFile::open_with_options(&corrupt, &options) {
        Ok(file) => matches!(file.lookup("beta"), Err(MdictError::InvalidData(_))),
        Err(error) => matches!(error, MdictError::InvalidData(_)),
    };
    std::fs::remove_file(&corrupt)?;

    let limited = scratch.join("synthetic_limited_record.mdx");
    bytes[last] ^= 1;
    std::fs::write(&limited, &bytes)?;
    let limited_options = OpenOptions::new()
        .with_checksum_policy(ChecksumPolicy::Verify)
        .with_limits(Limits::new().with_materialized_record_bytes(64));
    let record_limit_rejected = match MdxFile::open_with_options(&limited, &limited_options) {
        Ok(file) => matches!(file.lookup("beta"), Err(MdictError::LimitExceeded { .. })),
        Err(error) => matches!(error, MdictError::LimitExceeded { .. }),
    };
    std::fs::remove_file(&limited)?;

    let mut mdd_builder = MddBuilder::new();
    mdd_builder.add_resource("/style.css", b"body { color: black; }")?;
    mdd_builder.add_resource("/image.png", b"\x89PNG\r\n\x1a\noriginal-fixture")?;
    mdd_builder.add_resource("/large.bin", &[7_u8; 4096])?;
    let mut mdd_bytes = Vec::new();
    mdd_builder.finish(&mut mdd_bytes)?;
    let mdd_source = scratch.join("synthetic_resources.mdd");
    std::fs::write(&mdd_source, &mdd_bytes)?;
    let resources = MddFile::open_with_options(&mdd_source, &options)?;
    let resource_lookup_correct = resources
        .lookup("/style.css")?
        .is_some_and(|record| record.bytes() == b"body { color: black; }")
        && resources.lookup("/missing.css")?.is_none();
    drop(resources);
    std::fs::remove_file(&mdd_source)?;

    let mdd_last = mdd_bytes.len() - 1;
    mdd_bytes[mdd_last] ^= 1;
    let mdd_corrupt = scratch.join("synthetic_corrupt_resource.mdd");
    std::fs::write(&mdd_corrupt, &mdd_bytes)?;
    let corrupt_resource_rejected = match MddFile::open_with_options(&mdd_corrupt, &options) {
        Ok(file) => matches!(file.lookup("/large.bin"), Err(MdictError::InvalidData(_))),
        Err(error) => matches!(error, MdictError::InvalidData(_)),
    };
    std::fs::remove_file(&mdd_corrupt)?;

    mdd_bytes[mdd_last] ^= 1;
    let mdd_limited = scratch.join("synthetic_limited_resource.mdd");
    std::fs::write(&mdd_limited, &mdd_bytes)?;
    let resource_limit_rejected = match MddFile::open_with_options(&mdd_limited, &limited_options) {
        Ok(file) => matches!(
            file.lookup("/large.bin"),
            Err(MdictError::LimitExceeded { .. })
        ),
        Err(error) => matches!(error, MdictError::LimitExceeded { .. }),
    };
    std::fs::remove_file(&mdd_limited)?;
    println!(
        "synthetic_redirects_correct={redirects_correct} \
         synthetic_source_change_rejected={source_change_rejected} \
         corrupt_record_rejected={corrupt_record_rejected} \
         record_limit_rejected={record_limit_rejected} \
         resource_lookup_correct={resource_lookup_correct} \
         corrupt_resource_rejected={corrupt_resource_rejected} \
         resource_limit_rejected={resource_limit_rejected}"
    );
    if !(redirects_correct
        && source_change_rejected
        && corrupt_record_rejected
        && record_limit_rejected
        && resource_lookup_correct
        && corrupt_resource_rejected
        && resource_limit_rejected)
    {
        return Err("synthetic parser boundary check failed".into());
    }
    Ok(())
}

fn image_signature(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "jpeg"
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "gif"
    } else if std::str::from_utf8(bytes).is_ok_and(|text| text.trim_start().starts_with("<svg")) {
        "svg"
    } else {
        "unknown"
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let directory = PathBuf::from(std::env::args().nth(1).ok_or("missing sample directory")?);
    let scratch = PathBuf::from(
        std::env::args()
            .nth(2)
            .ok_or("missing ignored scratch directory")?,
    );
    let mode = std::env::args()
        .nth(3)
        .unwrap_or_else(|| "build".to_owned());
    std::fs::create_dir_all(&scratch)?;
    if mode == "synthetic" {
        return synthetic_checks(&scratch);
    }
    let sidecar = scratch.join("probe-key-index.aaidx");
    let mdx = std::fs::read_dir(&directory)?
        .filter_map(|entry| entry.ok().map(|item| item.path()))
        .find(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("mdx"))
        })
        .ok_or("no MDX found")?;
    let mdd = mdx.with_extension("mdd");
    if !mdd.is_file() {
        return Err("paired MDD missing".into());
    }

    let options = OpenOptions::new().with_checksum_policy(ChecksumPolicy::Verify);
    if mode == "resource-audit" {
        let started = Instant::now();
        let resources = MddFile::open_with_options(&mdd, &options)?;
        let mut css = 0_usize;
        let mut css_utf8 = 0_usize;
        let mut images = 0_usize;
        let mut image_magic_match = 0_usize;
        let mut image_magic_mismatch = 0_usize;
        let mut image_mismatch_svg = 0_usize;
        let mut image_mismatch_raster = 0_usize;
        let mut svg_mismatch_utf8 = 0_usize;
        let mut svg_mismatch_xml_root = 0_usize;
        let mut svg_mismatch_has_svg_tag = 0_usize;
        let mut svg_mismatch_html_prefix = 0_usize;
        let mut audio = 0_usize;
        let mut other = 0_usize;
        let mut read_errors = 0_usize;
        let mut total_bytes = 0_usize;
        let mut max_bytes = 0_usize;
        for key in resources.keys() {
            let key = key?;
            let lower = key.key().to_ascii_lowercase();
            let record = match resources.lookup(key.key()) {
                Ok(Some(record)) => record,
                Ok(None) | Err(_) => {
                    read_errors += 1;
                    continue;
                }
            };
            let bytes = record.bytes();
            total_bytes += bytes.len();
            max_bytes = max_bytes.max(bytes.len());
            if lower.ends_with(".css") {
                css += 1;
                css_utf8 += usize::from(std::str::from_utf8(bytes).is_ok());
            } else if [".png", ".jpg", ".jpeg", ".gif", ".svg"]
                .iter()
                .any(|ext| lower.ends_with(ext))
            {
                images += 1;
                let signature = image_signature(bytes);
                let matches = match signature {
                    "png" => lower.ends_with(".png"),
                    "jpeg" => lower.ends_with(".jpg") || lower.ends_with(".jpeg"),
                    "gif" => lower.ends_with(".gif"),
                    "svg" => lower.ends_with(".svg"),
                    _ => false,
                };
                if matches {
                    image_magic_match += 1;
                } else {
                    image_magic_mismatch += 1;
                    if lower.ends_with(".svg") {
                        image_mismatch_svg += 1;
                        if let Ok(text) = std::str::from_utf8(bytes) {
                            let text = text.trim_start_matches('\u{feff}').trim_start();
                            svg_mismatch_has_svg_tag += usize::from(text.contains("<svg"));
                            svg_mismatch_html_prefix += usize::from(
                                text.starts_with("<!DOCTYPE html") || text.starts_with("<html"),
                            );
                            if let Some((_, after_prolog)) = text
                                .starts_with("<?xml")
                                .then(|| text.split_once("?>"))
                                .flatten()
                            {
                                svg_mismatch_xml_root +=
                                    usize::from(after_prolog.trim_start().starts_with("<svg"));
                            }
                        } else {
                            svg_mismatch_utf8 += 1;
                        }
                    } else {
                        image_mismatch_raster += 1;
                    }
                }
            } else if [".mp3", ".wav", ".ogg", ".m4a"]
                .iter()
                .any(|ext| lower.ends_with(ext))
            {
                audio += 1;
            } else {
                other += 1;
            }
        }
        println!(
            "mdd_resources={} css={css} css_utf8={css_utf8} images={images} \
             image_magic_match={image_magic_match} image_magic_mismatch={image_magic_mismatch} \
             image_mismatch_svg={image_mismatch_svg} image_mismatch_raster={image_mismatch_raster} \
             svg_mismatch_utf8={svg_mismatch_utf8} svg_mismatch_xml_root={svg_mismatch_xml_root} \
             svg_mismatch_has_svg_tag={svg_mismatch_has_svg_tag} \
             svg_mismatch_html_prefix={svg_mismatch_html_prefix} \
             audio={audio} other={other} read_errors={read_errors} \
             total_bytes={total_bytes} max_bytes={max_bytes} seconds={:.3}",
            resources.len(),
            started.elapsed().as_secs_f64()
        );
        return Ok(());
    }
    let started = Instant::now();
    let dictionary = MdxFile::open_with_options(&mdx, &options)?;
    println!(
        "mdx_entries={} open_seconds={:.3}",
        dictionary.len(),
        started.elapsed().as_secs_f64()
    );
    if mode == "redirect-audit" || mode == "redirect-audit-all" {
        let total = usize::try_from(dictionary.len())?;
        let strata = if mode == "redirect-audit-all" {
            total
        } else {
            total.min(512)
        };
        let mut next_stratum = 0;
        let mut redirects = 0_usize;
        let mut non_redirects = 0_usize;
        let mut record_errors = 0_usize;
        let mut lookup_errors = 0_usize;
        let mut missing_direct = 0_usize;
        let mut missing_later = 0_usize;
        let mut missing_duplicate_source = 0_usize;
        let mut missing_lowercase_found = 0_usize;
        let mut missing_uppercase_found = 0_usize;
        let mut outcomes = [0_usize; 5];
        let started = Instant::now();
        for (position, key) in dictionary.keys().enumerate() {
            if next_stratum == strata {
                break;
            }
            if position != next_stratum * total / strata {
                continue;
            }
            next_stratum += 1;
            let key = key?;
            match dictionary.entry_at(key.ordinal()) {
                Ok(Some(entry)) if entry.text().trim().starts_with("@@@LINK=") => {
                    redirects += 1;
                    match resolve_redirect(&dictionary, key.key(), 8) {
                        Ok(outcome) => {
                            if outcome == RedirectOutcome::Missing {
                                let target = entry
                                    .text()
                                    .trim()
                                    .strip_prefix("@@@LINK=")
                                    .expect("redirect was classified above")
                                    .trim();
                                if dictionary.lookup(target)?.is_some() {
                                    missing_later += 1;
                                } else {
                                    missing_direct += 1;
                                    missing_lowercase_found += usize::from(
                                        dictionary.lookup(&target.to_lowercase())?.is_some(),
                                    );
                                    missing_uppercase_found += usize::from(
                                        dictionary.lookup(&target.to_uppercase())?.is_some(),
                                    );
                                }
                                if dictionary
                                    .locate(key.key())?
                                    .is_some_and(|matches| matches.len() > 1)
                                {
                                    missing_duplicate_source += 1;
                                }
                            }
                            let slot = match outcome {
                                RedirectOutcome::Resolved => 0,
                                RedirectOutcome::Missing => 1,
                                RedirectOutcome::Cycle => 2,
                                RedirectOutcome::DepthExceeded => 3,
                                RedirectOutcome::Malformed => 4,
                            };
                            outcomes[slot] += 1;
                        }
                        Err(_) => lookup_errors += 1,
                    }
                }
                Ok(Some(_)) => non_redirects += 1,
                Ok(None) | Err(_) => record_errors += 1,
            }
        }
        println!(
            "strata={next_stratum} redirects={redirects} non_redirects={non_redirects} \
             record_errors={record_errors} lookup_errors={lookup_errors} \
             resolved={} missing={} cycle={} depth={} malformed={} \
             missing_direct={missing_direct} missing_later={missing_later} \
             missing_duplicate_source={missing_duplicate_source} \
             missing_lowercase_found={missing_lowercase_found} \
             missing_uppercase_found={missing_uppercase_found} seconds={:.3}",
            outcomes[0],
            outcomes[1],
            outcomes[2],
            outcomes[3],
            outcomes[4],
            started.elapsed().as_secs_f64()
        );
        return Ok(());
    }
    if mode == "verify" {
        let index_options = KeyIndexOptions::new().with_scratch_directory(&scratch);
        let identity = dictionary.key_index_source_identity()?;
        let started = Instant::now();
        let index = dictionary.open_key_index(&sidecar, &identity, &index_options)?;
        let count = dictionary
            .locate_with_key_index(&index, "run")?
            .map_or(0, |matches| matches.len());
        println!(
            "cross_process_reopen_count={count} seconds={:.4}",
            started.elapsed().as_secs_f64()
        );
        drop(index);
        std::fs::remove_file(&sidecar)?;
        return Ok(());
    }
    if mode != "build" || sidecar.exists() {
        return Err("expected build mode and no existing sidecar".into());
    }
    for word in ["run", "went", "back out of"] {
        let started = Instant::now();
        if let Some(matches) = dictionary.locate(word)? {
            let mut lengths = Vec::new();
            let mut redirects = 0;
            for ordinal in matches.iter() {
                if let Some(entry) = dictionary.entry_at(ordinal)? {
                    let text = entry.text();
                    redirects += usize::from(text.trim_start().starts_with("@@@LINK"));
                    lengths.push(text.len());
                }
            }
            println!(
                "lookup={word:?} count={} redirects={} bytes={lengths:?} seconds={:.4}",
                matches.len(),
                redirects,
                started.elapsed().as_secs_f64()
            );
        } else {
            println!(
                "lookup={word:?} count=0 redirects=0 bytes=[] seconds={:.4}",
                started.elapsed().as_secs_f64()
            );
        }
    }
    let usage = dictionary.memory_usage()?;
    println!("accounted_peak_bytes={}", usage.peak_bytes());

    let mut seen = HashSet::new();
    let mut duplicate = None;
    let mut queries = Vec::new();
    for key in dictionary.keys() {
        let key = key?;
        if queries.len() < 100 && !queries.iter().any(|query| query == key.key()) {
            queries.push(key.key().to_owned());
        }
        if !seen.insert(key.key().to_owned()) && duplicate.is_none() {
            duplicate = Some(key.key().to_owned());
        }
    }
    if let Some(key) = duplicate {
        let matches = dictionary
            .locate(&key)?
            .ok_or("duplicate key missing from locator")?;
        let ordinals: HashSet<_> = matches.iter().map(|ordinal| ordinal.get()).collect();
        println!(
            "duplicate_lookup_count={} distinct_ordinals={}",
            matches.len(),
            ordinals.len()
        );
    }
    for pass in 1..=2 {
        let started = Instant::now();
        let mut found = 0;
        for key in &queries {
            found += usize::from(dictionary.lookup(key)?.is_some());
        }
        println!(
            "batch_pass={pass} queries={} found={found} seconds={:.4}",
            queries.len(),
            started.elapsed().as_secs_f64()
        );
    }
    let mut redirect_outcomes = [0_usize; 5];
    let mut redirect_sampled = 0;
    for key in dictionary.keys().take(2_000) {
        let key = key?;
        if let Some(entry) = dictionary.entry_at(key.ordinal())? {
            if entry.text().trim().starts_with("@@@LINK=") {
                let outcome = resolve_redirect(&dictionary, key.key(), 8)?;
                let slot = match outcome {
                    RedirectOutcome::Resolved => 0,
                    RedirectOutcome::Missing => 1,
                    RedirectOutcome::Cycle => 2,
                    RedirectOutcome::DepthExceeded => 3,
                    RedirectOutcome::Malformed => 4,
                };
                redirect_outcomes[slot] += 1;
                redirect_sampled += 1;
                if redirect_sampled == 100 {
                    break;
                }
            }
        }
    }
    println!(
        "redirect_sampled={redirect_sampled} resolved={} missing={} cycle={} depth={} malformed={}",
        redirect_outcomes[0],
        redirect_outcomes[1],
        redirect_outcomes[2],
        redirect_outcomes[3],
        redirect_outcomes[4]
    );

    let index_options = KeyIndexOptions::new().with_scratch_directory(&scratch);
    let started = Instant::now();
    let build = dictionary.build_key_index_to_path(&sidecar, &index_options, || false)?;
    println!(
        "sidecar_build_seconds={:.3}",
        started.elapsed().as_secs_f64()
    );
    let expected_source = build.source_identity();
    let started = Instant::now();
    let reopened = dictionary.open_key_index(&sidecar, &expected_source, &index_options)?;
    let first_count = dictionary
        .locate_with_key_index(&reopened, "run")?
        .map_or(0, |matches| matches.len());
    drop(reopened);
    let reopened = dictionary.open_key_index(&sidecar, &expected_source, &index_options)?;
    let second_count = dictionary
        .locate_with_key_index(&reopened, "run")?
        .map_or(0, |matches| matches.len());
    println!(
        "sidecar_reopen_seconds={:.4} first_count={first_count} second_count={second_count}",
        started.elapsed().as_secs_f64()
    );
    drop(reopened);

    let mut header = vec![0_u8; 4096];
    let header_size = File::open(&mdx)?.read(&mut header)?;
    header.truncate(header_size);
    let truncated = scratch.join("truncated_header.mdx");
    std::fs::write(&truncated, &header[..32.min(header.len())])?;
    let truncated_rejected = MdxFile::open_with_options(&truncated, &options).is_err();
    std::fs::remove_file(&truncated)?;
    if header.len() > 16 {
        header[12] ^= 1;
    }
    let corrupt = scratch.join("corrupt_header.mdx");
    std::fs::write(&corrupt, header)?;
    let corrupt_rejected = MdxFile::open_with_options(&corrupt, &options).is_err();
    std::fs::remove_file(&corrupt)?;
    println!(
        "truncated_header_rejected={truncated_rejected} corrupt_header_rejected={corrupt_rejected}"
    );

    let started = Instant::now();
    let resources = MddFile::open_with_options(&mdd, &options)?;
    println!(
        "mdd_resources={} open_seconds={:.3}",
        resources.len(),
        started.elapsed().as_secs_f64()
    );
    let mut first_image = None;
    let mut first_css = None;
    for key in resources.keys() {
        let key = key?;
        let lower = key.key().to_ascii_lowercase();
        if first_css.is_none() && lower.ends_with(".css") {
            first_css = Some(key.key().to_owned());
        }
        if first_image.is_none()
            && [".png", ".jpg", ".jpeg", ".gif", ".svg"]
                .iter()
                .any(|ext| lower.ends_with(ext))
        {
            first_image = Some(key.key().to_owned());
        }
        if first_css.is_some() && first_image.is_some() {
            break;
        }
    }
    for (kind, key) in [("css", first_css), ("image", first_image)] {
        if let Some(key) = key {
            let started = Instant::now();
            let record = resources.lookup(&key)?;
            println!(
                "resource={kind} found={} bytes={} seconds={:.4}",
                record.is_some(),
                record.as_ref().map_or(0, |item| item.bytes().len()),
                started.elapsed().as_secs_f64()
            );
            if let Some(record) = record {
                if kind == "css" {
                    println!(
                        "resource_css_utf8={}",
                        std::str::from_utf8(record.bytes()).is_ok()
                    );
                } else {
                    let signature = image_signature(record.bytes());
                    let lower = key.to_ascii_lowercase();
                    let extension_match = match signature {
                        "png" => lower.ends_with(".png"),
                        "jpeg" => lower.ends_with(".jpg") || lower.ends_with(".jpeg"),
                        "gif" => lower.ends_with(".gif"),
                        "svg" => lower.ends_with(".svg"),
                        _ => false,
                    };
                    println!(
                        "resource_image_signature={signature} extension_match={extension_match}"
                    );
                }
            }
        }
    }
    Ok(())
}
