//! ELF symbol, demangling, DWARF file:line, and /proc/<pid>/maps load-bias resolution.

use gimli::{DwarfSections, EndianSlice, RunTimeEndian};
use object::elf::{PF_X, PT_LOAD};
use object::read::elf::{ElfFile64, ProgramHeader};
use object::{Endianness, Object, ObjectSection, ObjectSymbol, SymbolKind};
use serde::Serialize;
use std::borrow::Cow;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct SymbolEntry {
    pub raw_name: String,
    pub demangled: String,
    pub elf_addr: u64,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedPoint {
    pub spec: String,
    pub kind: String,
    pub matched: String,
    pub elf_addr: u64,
    pub runtime_addr: u64,
}

pub fn demangle_name(raw: &str) -> String {
    if let Ok(r) = rustc_demangle::try_demangle(raw) {
        return format!("{:#}", r);
    }
    if raw.starts_with("_Z") || raw.starts_with("__Z") {
        if let Ok(sym) = cpp_demangle::Symbol::new(raw) {
            if let Ok(s) = sym.demangle(&cpp_demangle::DemangleOptions::default()) {
                return s;
            }
        }
    }
    raw.to_string()
}

pub fn list_symbols(bin_path: &Path, filter: Option<&str>) -> Result<Vec<SymbolEntry>, String> {
    let data = fs::read(bin_path)
        .map_err(|e| format!("failed to read binary {}: {}", bin_path.display(), e))?;
    let file = object::File::parse(&*data)
        .map_err(|e| format!("failed to parse ELF {}: {}", bin_path.display(), e))?;

    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for sym in file.symbols().chain(file.dynamic_symbols()) {
        if sym.kind() != SymbolKind::Text {
            continue;
        }
        let addr = sym.address();
        if addr == 0 {
            continue;
        }
        let Ok(raw) = sym.name() else { continue };
        if raw.is_empty() {
            continue;
        }
        let demangled = demangle_name(raw);
        if let Some(needle) = filter {
            let needle_lc = needle.to_lowercase();
            if !raw.to_lowercase().contains(&needle_lc)
                && !demangled.to_lowercase().contains(&needle_lc)
            {
                continue;
            }
        }
        if seen.insert((raw.to_string(), addr)) {
            out.push(SymbolEntry {
                raw_name: raw.to_string(),
                demangled,
                elf_addr: addr,
                size: sym.size(),
            });
        }
    }
    out.sort_by_key(|s| (s.elf_addr, s.raw_name.clone()));
    Ok(out)
}

/// Compute the runtime load bias for `bin_path` mapped inside `pid` via `/proc/<pid>/maps`.
/// For any ELF virtual address `vaddr`, `runtime_addr = vaddr.wrapping_add(load_bias)`.
pub fn compute_load_bias(
    pid: libc::pid_t,
    bin_path: &Path,
    elf_bytes: &[u8],
) -> Result<u64, String> {
    let elf = ElfFile64::<Endianness>::parse(elf_bytes).map_err(|e| {
        format!(
            "not a valid 64-bit ELF binary {}: {}",
            bin_path.display(),
            e
        )
    })?;
    let endian = elf.endian();

    // Find executable PT_LOAD segment in ELF (fallback to first PT_LOAD).
    let mut exec_seg: Option<(u64, u64)> = None;
    let mut first_load: Option<(u64, u64)> = None;
    for ph in elf.elf_program_headers() {
        if ph.p_type(endian) == PT_LOAD {
            let p_vaddr = ph.p_vaddr(endian);
            let p_offset = ph.p_offset(endian);
            if first_load.is_none() {
                first_load = Some((p_vaddr, p_offset));
            }
            if (ph.p_flags(endian) & PF_X) != 0 && exec_seg.is_none() {
                exec_seg = Some((p_vaddr, p_offset));
            }
        }
    }
    let (p_vaddr, p_offset) = exec_seg
        .or(first_load)
        .ok_or_else(|| format!("no PT_LOAD segment found in {}", bin_path.display()))?;

    let target_meta = fs::metadata(bin_path).ok();
    let target_canon = fs::canonicalize(bin_path).unwrap_or_else(|_| bin_path.to_path_buf());
    let target_str = target_canon.to_string_lossy();

    let maps_path = format!("/proc/{pid}/maps");
    let maps =
        fs::read_to_string(&maps_path).map_err(|e| format!("failed to read {maps_path}: {e}"))?;

    let mut fallback_bias: Option<u64> = None;
    for line in maps.lines() {
        // Format: start-end perms offset dev inode pathname
        let mut parts = line.split_whitespace();
        let Some(range) = parts.next() else { continue };
        let Some(perms) = parts.next() else { continue };
        let Some(off_hex) = parts.next() else {
            continue;
        };
        let _dev = parts.next();
        let Some(inode_str) = parts.next() else {
            continue;
        };
        let pathname = parts.collect::<Vec<_>>().join(" ");
        if pathname.is_empty() {
            continue;
        }
        let clean_path = pathname.trim_end_matches(" (deleted)");
        let inode: u64 = inode_str.parse().unwrap_or(0);

        let path_matches = clean_path == target_str.as_ref()
            || target_meta
                .as_ref()
                .map(|m| inode != 0 && m.ino() == inode)
                .unwrap_or(false);
        if !path_matches {
            continue;
        }

        let Some((start_hex, _end_hex)) = range.split_once('-') else {
            continue;
        };
        let Ok(map_start) = u64::from_str_radix(start_hex, 16) else {
            continue;
        };
        let Ok(map_off) = u64::from_str_radix(off_hex, 16) else {
            continue;
        };

        let runtime_file_zero = map_start.wrapping_sub(map_off);
        let elf_file_zero = p_vaddr.wrapping_sub(p_offset);
        let bias = runtime_file_zero.wrapping_sub(elf_file_zero);

        if perms.contains('x') {
            return Ok(bias);
        }
        if fallback_bias.is_none() {
            fallback_bias = Some(bias);
        }
    }

    fallback_bias.ok_or_else(|| {
        format!(
            "could not find mapping for {} in {}",
            target_canon.display(),
            maps_path
        )
    })
}

fn elf_vaddr_bounds(elf_bytes: &[u8]) -> Option<(u64, u64)> {
    let elf = ElfFile64::<Endianness>::parse(elf_bytes).ok()?;
    let endian = elf.endian();
    let mut min_v = u64::MAX;
    let mut max_v = 0u64;
    for ph in elf.elf_program_headers() {
        if ph.p_type(endian) == PT_LOAD {
            let start = ph.p_vaddr(endian);
            let end = start.saturating_add(ph.p_memsz(endian));
            if start < min_v {
                min_v = start;
            }
            if end > max_v {
                max_v = end;
            }
        }
    }
    if min_v <= max_v && min_v != u64::MAX {
        Some((min_v, max_v))
    } else {
        None
    }
}

fn parse_offset(s: &str) -> Result<u64, String> {
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        u64::from_str_radix(hex, 16).map_err(|e| format!("invalid hex offset '{s}': {e}"))
    } else {
        s.parse::<u64>()
            .map_err(|e| format!("invalid decimal offset '{s}': {e}"))
    }
}

fn resolve_dwarf_line(
    elf_bytes: &[u8],
    file_query: &str,
    target_line: u64,
) -> Result<(u64, String), String> {
    let obj = object::File::parse(elf_bytes)
        .map_err(|e| format!("failed to parse ELF for DWARF: {e}"))?;
    let endian = if obj.is_little_endian() {
        RunTimeEndian::Little
    } else {
        RunTimeEndian::Big
    };

    let load_section = |id: gimli::SectionId| -> Result<Cow<'_, [u8]>, gimli::Error> {
        match obj.section_by_name(id.name()) {
            Some(sec) => Ok(sec.uncompressed_data().unwrap_or(Cow::Borrowed(&[]))),
            None => Ok(Cow::Borrowed(&[])),
        }
    };

    let dwarf_sections = DwarfSections::load(&load_section)
        .map_err(|e| format!("failed to load DWARF sections: {e}"))?;
    let dwarf = dwarf_sections.borrow(|section| EndianSlice::new(section, endian));

    let query_norm = file_query.replace('\\', "/");
    let query_suffix = format!("/{}", query_norm.trim_start_matches("./"));

    let mut exact_stmt: Option<(u64, String)> = None;
    let mut exact_any: Option<(u64, String)> = None;
    let mut nearest_after: Option<(u64, u64, String)> = None; // (line_diff, addr, desc)

    let mut units = dwarf.units();
    while let Some(header) = units
        .next()
        .map_err(|e| format!("DWARF unit iteration error: {e}"))?
    {
        let unit = dwarf
            .unit(header)
            .map_err(|e| format!("DWARF unit parse error: {e}"))?;
        let Some(program) = unit.line_program.clone() else {
            continue;
        };

        let comp_dir = unit
            .comp_dir
            .as_ref()
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default();

        let mut rows = program.rows();
        while let Some((line_header, row)) = rows
            .next_row()
            .map_err(|e| format!("DWARF line row error: {e}"))?
        {
            if row.end_sequence() {
                continue;
            }
            let Some(line_nz) = row.line() else { continue };
            let line_no = line_nz.get();
            let Some(file_entry) = row.file(line_header) else {
                continue;
            };
            let file_name = dwarf
                .attr_string(&unit, file_entry.path_name())
                .ok()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            if file_name.is_empty() {
                continue;
            }

            let mut full_path = PathBuf::new();
            if !file_name.starts_with('/') {
                if let Some(dir_attr) = file_entry.directory(line_header) {
                    if let Ok(dir_s) = dwarf.attr_string(&unit, dir_attr) {
                        let dir_str = dir_s.to_string_lossy();
                        if !dir_str.starts_with('/') && !comp_dir.is_empty() {
                            full_path.push(&comp_dir);
                        }
                        full_path.push(dir_str.as_ref());
                    }
                } else if !comp_dir.is_empty() {
                    full_path.push(&comp_dir);
                }
            }
            full_path.push(&file_name);
            let full_norm = full_path.to_string_lossy().replace('\\', "/");

            let file_matches = full_norm == query_norm
                || file_name == query_norm
                || full_norm.ends_with(&query_suffix);
            if !file_matches {
                continue;
            }

            let addr = row.address();
            if addr == 0 {
                continue;
            }
            let desc = format!("{}:{}", full_norm, line_no);

            if line_no == target_line {
                if row.is_stmt() {
                    if exact_stmt.as_ref().map(|(a, _)| addr < *a).unwrap_or(true) {
                        exact_stmt = Some((addr, desc));
                    }
                } else if exact_any.as_ref().map(|(a, _)| addr < *a).unwrap_or(true) {
                    exact_any = Some((addr, desc));
                }
            } else if line_no > target_line && line_no - target_line <= 5 {
                let diff = line_no - target_line;
                let better = match &nearest_after {
                    None => true,
                    Some((d, a, _)) => (diff, addr) < (*d, *a),
                };
                if better {
                    nearest_after = Some((diff, addr, desc));
                }
            }
        }
    }

    if let Some(res) = exact_stmt.or(exact_any) {
        return Ok(res);
    }
    if let Some((_, addr, desc)) = nearest_after {
        return Ok((addr, desc));
    }
    Err(format!(
        "DWARF location '{}:{}' not found (ensure binary was built with -g)",
        file_query, target_line
    ))
}

/// Resolve a point specification (`0xADDR`, `file:line`, `symbol`, or `symbol+0xOFF`)
/// into both ELF and runtime addresses.
pub fn resolve_point(
    bin_path: &Path,
    elf_bytes: &[u8],
    load_bias: u64,
    spec: &str,
) -> Result<ResolvedPoint, String> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err("empty breakpoint specification".to_string());
    }

    // 1. Raw hex address: `0x...` or `raw:0x...`
    if let Some(raw_hex) = trimmed.strip_prefix("raw:") {
        let addr = parse_offset(raw_hex)?;
        return Ok(ResolvedPoint {
            spec: spec.to_string(),
            kind: "raw_addr".to_string(),
            matched: format!("0x{:x}", addr),
            elf_addr: addr.wrapping_sub(load_bias),
            runtime_addr: addr,
        });
    }
    if trimmed.starts_with("0x") || trimmed.starts_with("0X") {
        let val = parse_offset(trimmed)?;
        let (elf_addr, runtime_addr) = if let Some((min_v, max_v)) = elf_vaddr_bounds(elf_bytes) {
            if val >= min_v && val < max_v {
                (val, val.wrapping_add(load_bias))
            } else {
                (val.wrapping_sub(load_bias), val)
            }
        } else {
            (val, val.wrapping_add(load_bias))
        };
        return Ok(ResolvedPoint {
            spec: spec.to_string(),
            kind: "hex_addr".to_string(),
            matched: format!("0x{:x}", runtime_addr),
            elf_addr,
            runtime_addr,
        });
    }

    // 2. DWARF `file:line` (distinguish from C++ `ns::fn` by checking single `:` followed by digits)
    if let Some((left, right)) = trimmed.rsplit_once(':') {
        if !left.ends_with(':') && !right.is_empty() && right.chars().all(|c| c.is_ascii_digit()) {
            let line: u64 = right
                .parse()
                .map_err(|e| format!("invalid line number in '{spec}': {e}"))?;
            let (elf_addr, matched) = resolve_dwarf_line(elf_bytes, left, line)?;
            return Ok(ResolvedPoint {
                spec: spec.to_string(),
                kind: "dwarf_line".to_string(),
                matched,
                elf_addr,
                runtime_addr: elf_addr.wrapping_add(load_bias),
            });
        }
    }

    // 3. Symbol or `symbol+offset`
    let (sym_query, plus_off) = if let Some((s, off)) = trimmed.rsplit_once('+') {
        if off.starts_with("0x")
            || off.starts_with("0X")
            || (!off.is_empty() && off.chars().all(|c| c.is_ascii_digit()))
        {
            (s.trim(), parse_offset(off.trim())?)
        } else {
            (trimmed, 0)
        }
    } else {
        (trimmed, 0)
    };

    let all_syms = list_symbols(bin_path, None)?;
    // Tier 1: exact raw or exact demangled match
    let mut matches: Vec<&SymbolEntry> = all_syms
        .iter()
        .filter(|s| s.raw_name == sym_query || s.demangled == sym_query)
        .collect();

    // Tier 2: demangled function name before '(' matches exactly (e.g. `worker_a` matches `worker_a(int)`)
    if matches.is_empty() {
        matches = all_syms
            .iter()
            .filter(|s| {
                let base = s.demangled.split('(').next().unwrap_or(&s.demangled);
                base == sym_query || base.ends_with(&format!("::{sym_query}"))
            })
            .collect();
    }

    // Tier 3: unique substring match
    if matches.is_empty() {
        matches = all_syms
            .iter()
            .filter(|s| s.raw_name.contains(sym_query) || s.demangled.contains(sym_query))
            .collect();
    }

    if matches.is_empty() {
        return Err(format!(
            "symbol '{sym_query}' not found in {} (try `racepin symbols {}`)",
            bin_path.display(),
            bin_path.display()
        ));
    }
    if matches.len() > 1 {
        // Deduplicate identical addresses (e.g. symtab + dynsym alias)
        let first_addr = matches[0].elf_addr;
        if !matches.iter().all(|m| m.elf_addr == first_addr) {
            let preview: Vec<String> = matches
                .iter()
                .take(8)
                .map(|m| format!("{} (0x{:x})", m.demangled, m.elf_addr))
                .collect();
            return Err(format!(
                "ambiguous symbol '{}' matched {} functions: {}",
                sym_query,
                matches.len(),
                preview.join(", ")
            ));
        }
    }

    let chosen = matches[0];
    let elf_addr = chosen.elf_addr.wrapping_add(plus_off);
    let runtime_addr = elf_addr.wrapping_add(load_bias);
    let matched = if plus_off > 0 {
        format!("{}+0x{:x}", chosen.demangled, plus_off)
    } else {
        chosen.demangled.clone()
    };

    Ok(ResolvedPoint {
        spec: spec.to_string(),
        kind: "symbol".to_string(),
        matched,
        elf_addr,
        runtime_addr,
    })
}
