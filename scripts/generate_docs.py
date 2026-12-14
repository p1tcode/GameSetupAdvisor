#!/usr/bin/env python3
"""Generate reference documentation under docs/reference/ from data/knowledge/*.

Reads:
  - data/knowledge/advice.toml
  - data/knowledge/rules/*.toml
  - data/knowledge/env_vars.toml
  - data/knowledge/components.toml
  - data/knowledge/exceptions.toml
  - data/games/*.toml
  - data/engines/*.toml

Writes:
  - docs/reference/rules.md
  - docs/reference/tweaks.md
  - docs/reference/sources.md

Use --check in CI to verify checked-in docs match the TOML catalogs.
"""

from __future__ import annotations

import argparse
from collections import defaultdict
from pathlib import Path
import re
import sys
import tomllib

ROOT = Path(__file__).resolve().parent.parent
KNOWLEDGE_DIR = ROOT / "data" / "knowledge"
RULES_DIR = KNOWLEDGE_DIR / "rules"
GAMES_DIR = ROOT / "data" / "games"
ENGINES_DIR = ROOT / "data" / "engines"
REF_DIR = ROOT / "docs" / "reference"

BANNER = (
    "<!-- AUTO-GENERATED FILE — DO NOT EDIT DIRECTLY. -->\n"
    "<!-- Regenerate with: python3 scripts/generate_docs.py -->\n\n"
)


def md_escape(text: object) -> str:
    s = str(text).replace("\r\n", "\n").replace("\n", " ").strip()
    s = re.sub(r"\s+", " ", s)
    return s.replace("|", "\\|")


def code_cell(text: object) -> str:
    s = str(text).strip()
    if not s:
        return "—"
    return f"`{s.replace('`', '')}`"


def sort_source_key(source_id: str) -> tuple[int, str, int]:
    m = re.fullmatch(r"([A-Za-z]+)(\d+)", source_id)
    if m:
        prefix, num = m.group(1), int(m.group(2))
        order = {"K": 0, "S": 1, "G": 2, "CAP": 3}.get(prefix, 4)
        return (order, prefix, num)
    return (9, source_id, 0)


def load_toml(path: Path) -> dict:
    return tomllib.loads(path.read_text(encoding="utf-8"))


def collect_data() -> dict:
    advice_doc = load_toml(KNOWLEDGE_DIR / "advice.toml")
    env_doc = load_toml(KNOWLEDGE_DIR / "env_vars.toml")
    components_doc = load_toml(KNOWLEDGE_DIR / "components.toml")
    exceptions_doc = load_toml(KNOWLEDGE_DIR / "exceptions.toml")

    dsl_files: list[tuple[str, dict]] = []
    for path in sorted(RULES_DIR.glob("*.toml")):
        dsl_files.append((path.name, load_toml(path)))

    games: list[tuple[str, dict]] = []
    if GAMES_DIR.is_dir():
        for path in sorted(GAMES_DIR.glob("*.toml")):
            games.append((path.name, load_toml(path)))

    engines: list[tuple[str, dict]] = []
    if ENGINES_DIR.is_dir():
        for path in sorted(ENGINES_DIR.glob("*.toml")):
            engines.append((path.name, load_toml(path)))

    return {
        "advice": advice_doc,
        "dsl_files": dsl_files,
        "env": env_doc,
        "components": components_doc,
        "exceptions": exceptions_doc,
        "games": games,
        "engines": engines,
    }


def merge_sources(data: dict) -> dict[str, dict]:
    merged: dict[str, dict] = {}
    for src in data["advice"].get("sources", []):
        merged[src["id"]] = dict(src)
    for _fname, doc in data["dsl_files"]:
        for src in doc.get("sources", []):
            merged.setdefault(src["id"], dict(src))
    for src in data["components"].get("sources", []):
        merged.setdefault(src["id"], dict(src))
    for src in data["exceptions"].get("sources", []):
        merged.setdefault(src["id"], dict(src))
    return merged


def render_sources_md(data: dict) -> str:
    sources = merge_sources(data)
    cases = data["advice"].get("cases", [])

    lines: list[str] = [
        BANNER,
        "# Source Register (Auto-Generated)\n\n",
        "All advice rules, component capabilities, and probes in GameSetupAdvisor trace back to pinned\n",
        "upstream sources recorded in `data/knowledge/advice.toml`, `data/knowledge/rules/*.toml`, and\n",
        "`data/knowledge/components.toml`.\n\n",
        f"- **Total pinned sources:** {len(sources)}\n",
        f"- **Historical comparison cases:** {len(cases)}\n\n",
        "For narrative research notes and earlier manual evaluations, see [Sources overview](../sources.md) and\n",
        "[Advice review notes](../advice-review.md).\n\n",
        "## Source Catalog\n\n",
        "| ID | Strength | Checked | Source & Pinned Revision | Scope |\n",
        "| --- | --- | --- | --- | --- |\n",
    ]

    for sid in sorted(sources.keys(), key=sort_source_key):
        src = sources[sid]
        strength = md_escape(src.get("strength", "—")).upper()
        checked = md_escape(src.get("checked", "—"))
        url = src.get("url", "")
        rev = md_escape(src.get("revision", ""))
        loc = md_escape(src.get("location", ""))
        scope_parts = [p for p in [md_escape(src.get("scope", "")), loc] if p]
        scope = " — ".join(scope_parts) if scope_parts else "—"
        if url:
            link = f"[{sid}]({url})"
            if rev:
                link += f" (`{rev}`)"
        else:
            link = f"`{rev}`" if rev else "—"
        lines.append(f"| `{sid}` | {strength} | {checked} | {link} | {scope} |\n")

    if cases:
        lines.extend([
            "\n## Historical Comparison Cases\n\n",
            "These entries in `data/knowledge/advice.toml` provide neutral historical context in report details;\n",
            "they are not prescriptive recommendations.\n\n",
            "| Case ID | Source | Steam App ID | Runner | GPU | Outcome |\n",
            "| --- | --- | --- | --- | --- | --- |\n",
        ])
        for c in cases:
            lines.append(
                f"| `{c['id']}` | `{c.get('source', '—')}` | `{c.get('steam_app_id', '—')}` | "
                f"{md_escape(c.get('runner', '—'))} | {md_escape(c.get('gpu', '—'))} | "
                f"{md_escape(c.get('outcome', '—'))} |\n"
            )

    return "".join(lines)


def render_rules_md(data: dict) -> str:
    advice_doc = data["advice"]
    core_rules = advice_doc.get("rules", [])
    dsl_groups: list[tuple[str, list[dict]]] = [
        (fname, doc.get("rules", [])) for fname, doc in data["dsl_files"] if doc.get("rules")
    ]
    dsl_count = sum(len(rs) for _, rs in dsl_groups)
    total_rules = len(core_rules) + dsl_count

    capabilities = data["components"].get("capabilities", [])
    runner_artifacts = data["components"].get("runner_artifacts", [])
    exceptions = data["exceptions"].get("entries", [])
    sources = merge_sources(data)

    lines: list[str] = [
        BANNER,
        "# Rule & Check Reference (Auto-Generated)\n\n",
        "This reference is generated directly from `data/knowledge/advice.toml`, `data/knowledge/rules/*.toml`,\n",
        "`data/knowledge/components.toml`, `data/knowledge/exceptions.toml`, `data/games/*.toml`, and\n",
        "`data/engines/*.toml`.\n\n",
        f"- **Knowledge catalog version (`advice.toml`):** `{advice_doc.get('version', 'unknown')}`\n",
        f"- **Total active rules:** **{total_rules}** ({len(core_rules)} core rules in `advice.toml` + {dsl_count} declarative DSL rules in `rules/*.toml`)\n",
        f"- **Pinned sources:** {len(sources)}\n",
        f"- **Component capabilities:** {len(capabilities)} (`components.toml` v`{data['components'].get('version', 'unknown')}`)\n",
        f"- **Game & engine config probes:** {len(data['games'])} game(s), {len(data['engines'])} engine(s)\n\n",
        "## Rule Index\n\n",
        "| Rule ID | Catalog Source | Version | Target | Priority | Title | Sources |\n",
        "| --- | --- | --- | --- | --- | --- | --- |\n",
    ]

    all_sections: list[tuple[str, list[dict]]] = [("`advice.toml`", core_rules)]
    for fname, rules in dsl_groups:
        all_sections.append((f"`rules/{fname}`", rules))

    for origin_label, rules in all_sections:
        for r in rules:
            rid = r["id"]
            ver = r.get("version", 1)
            target = code_cell(r.get("target", r.get("evaluator", "—")))
            prio = r.get("priority", "—")
            title = md_escape(r.get("title", ""))
            srcs = ", ".join(f"`{s}`" for s in r.get("sources", [])) or "—"
            lines.append(
                f"| `{rid}` | {origin_label} | v{ver} | {target} | {prio} | {title} | {srcs} |\n"
            )

    lines.append("\n## Detailed Rule Specifications\n\n")
    for origin_label, rules in all_sections:
        lines.append(f"### Rules from {origin_label}\n\n")
        for r in rules:
            rid = r["id"]
            lines.append(f"#### `{rid}` — {md_escape(r.get('title', ''))}\n\n")
            meta_parts = [f"Version: `v{r.get('version', 1)}`"]
            if "target" in r:
                meta_parts.append(f"Target: `{r['target']}`")
            if "evaluator" in r:
                meta_parts.append(f"Evaluator: `{r['evaluator']}`")
            if "priority" in r:
                meta_parts.append(f"Priority: `{r['priority']}`")
            if r.get("launchers"):
                meta_parts.append("Launchers: " + ", ".join(f"`{x}`" for x in r["launchers"]))
            review = r.get("review") or {}
            if review:
                meta_parts.append(
                    f"Reviewed: `{review.get('date', '—')}` by {md_escape(review.get('reviewer', '—'))}"
                )
            lines.append("- **Metadata:** " + " · ".join(meta_parts) + "\n")
            raw_rationale = r.get("rationale", "")
            # Strip runtime DSL template placeholders like " ({actual})" from static reference prose.
            doc_rationale = raw_rationale.replace(" ({actual})", "").replace("{actual}", "the detected value")
            lines.append(f"- **Rationale:** {md_escape(doc_rationale)}\n")
            srcs = r.get("sources", [])
            if srcs:
                src_links = []
                for sid in srcs:
                    url = sources.get(sid, {}).get("url")
                    src_links.append(f"[`{sid}`]({url})" if url else f"`{sid}`")
                lines.append("- **Sources:** " + ", ".join(src_links) + "\n")
            lims = r.get("limitations", [])
            if lims:
                lines.append("- **Limitations & conditions:**\n")
                for lim in lims:
                    lines.append(f"  - {md_escape(lim)}\n")
            lines.append("\n")

    lines.append("## Component Capabilities & Runner Artifacts\n\n")
    if capabilities:
        lines.append("| Capability ID | Component | Minimum Version | Required Vulkan Extension | Sources |\n")
        lines.append("| --- | --- | --- | --- | --- |\n")
        for cap in capabilities:
            min_ver = f"{cap.get('min_major', '?')}.{cap.get('min_minor', '?')}"
            ext = code_cell(cap.get("required_vulkan_extension", ""))
            srcs = ", ".join(f"`{s}`" for s in cap.get("sources", [])) or "—"
            lines.append(
                f"| `{cap['id']}` | `{cap.get('component', '—')}` | `{min_ver}+` | {ext} | {srcs} |\n"
            )
        lines.append("\n")
    if runner_artifacts:
        total_files = sum(
            len(ra.get("files", [])) + sum(len(c.get("files", [])) for c in ra.get("components", []))
            for ra in runner_artifacts
        )
        lines.append(
            f"- **Verified runner artifact sets:** {len(runner_artifacts)} entry script(s) with "
            f"{total_files} SHA-256 pinned component DLL references in `data/knowledge/components.toml`.\n\n"
        )

    lines.append("## Declarative Game & Engine Probes\n\n")
    if data["games"]:
        lines.append("### Game Probes (`data/games/*.toml`)\n\n")
        lines.append("| File | Title | Steam | GOG | Epic | Executables |\n")
        lines.append("| --- | --- | --- | --- | --- | --- |\n")
        for fname, g in data["games"]:
            ids = g.get("identifiers", {})
            steam = ", ".join(f"`{x}`" for x in ids.get("steam", [])) or "—"
            gog = ", ".join(f"`{x}`" for x in ids.get("gog", [])) or "—"
            epic = ", ".join(f"`{x}`" for x in ids.get("epic", [])) or "—"
            exes = ", ".join(f"`{x}`" for x in ids.get("executables", [])) or "—"
            lines.append(
                f"| `{fname}` | {md_escape(g.get('name', g.get('id', fname)))} | {steam} | {gog} | {epic} | {exes} |\n"
            )
        lines.append("\n")

    if data["engines"]:
        lines.append("### Engine Probes (`data/engines/*.toml`)\n\n")
        for fname, eng in data["engines"]:
            probes = eng.get("probes", {})
            keys = ", ".join(f"`{k}`" for k in probes.get("keys", [])) or "—"
            lines.append(
                f"- **`{fname}` ({md_escape(eng.get('name', eng.get('id', fname)))}):** "
                f"reads section `{probes.get('ini_section', '—')}` keys {keys} across "
                f"{len(probes.get('locations', []))} bounded config locations.\n"
            )
        lines.append("\n")

    lines.append("## Source-Pinned Exceptions (`data/knowledge/exceptions.toml`)\n\n")
    if exceptions:
        for exc in exceptions:
            lines.append(f"- `{exc}`\n")
    else:
        lines.append("No active exceptions are currently registered (`entries = []`).\n")

    return "".join(lines)


SCOPE_TITLES = {
    "graphics": "Graphics & Vulkan",
    "proton": "Proton Runtime & Compatibility",
    "nvapi": "NVIDIA NVAPI & DLSS",
    "pacing": "Frame Pacing, VSync & Overlays",
    "wine": "Wine CPU & Subsystem Controls",
    "wsi": "Window System Integration (WSI)",
    "overlay": "Overlays & Capture",
}


def render_tweaks_md(data: dict) -> str:
    env_doc = data["env"]
    vars_list = env_doc.get("vars", [])
    tier1 = [v for v in vars_list if v.get("tier") == "tier1"]
    collect_only = [v for v in vars_list if v.get("tier") == "collect_only"]
    tier1_profile_allowed = [v for v in tier1 if not v.get("private_path", False)]

    by_scope: dict[str, list[dict]] = defaultdict(list)
    for v in vars_list:
        by_scope[v.get("scope", "other")].append(v)

    lines: list[str] = [
        BANNER,
        "# Tweak & Environment Variable Reference (Auto-Generated)\n\n",
        "This catalog is generated directly from `data/knowledge/env_vars.toml` (the single source of truth\n",
        "shared by `gsa-launch`, `gsa-run`, `gsa-collect`, `gsa-core`, and `gsa-advice`).\n\n",
        f"- **Registry version:** `{env_doc.get('version', 'unknown')}`\n",
        f"- **Total tracked environment variables:** **{len(vars_list)}**\n",
        f"  - **Tier 1 (`gsa-run` allowlisted):** {len(tier1_profile_allowed)} variables selectable in `gsa-run` profiles "
        f"({len(tier1)} total Tier 1 entries)\n",
        f"  - **Collection-only (`collect_only`):** {len(collect_only)} variables inspected read-only for diagnosis/redaction\n",
        "- **Allowlisted `gsa-run` system wrappers:** `game-performance`, `gamemoderun`\n\n",
        "## Tier 1 vs Tier 2 (`custom_env`) vs Hard-Denied Variables\n\n",
        "- **Tier 1 (Curated Allowlist):** Validated by strict value grammars in `gsa-launch` and selectable directly in\n",
        "  the Desktop **Tweaks** tab or `gsadvisor profile set --env KEY=VALUE`.\n",
        "- **Tier 2 (`custom_env`, opt-in):** Allows custom engine/Wine variables (including validated `WINEDLLOVERRIDES`) when\n",
        "  explicitly requested, subject to identifier validation and the hard-deny filter.\n",
        "- **Hard-Denied (Never Allowed):** `LD_*` (`LD_PRELOAD`, `LD_LIBRARY_PATH`, `LD_AUDIT`), `BASH_FUNC_*`, `PYTHON*`,\n",
        "  `PATH`, `IFS`, `BASH_ENV`, `ENV`, `SHELL`, `HOME`, `USER`, `TMPDIR`, `XDG_*`, `WINEPREFIX`, `PROTONPATH`,\n",
        "  `STEAM_COMPAT_DATA_PATH`, `STEAM_COMPAT_CLIENT_INSTALL_PATH`, `GTK_MODULES`, `GTK_PATH`, `QT_PLUGIN_PATH`,\n",
        "  `GSA_DISABLE`, and similar loader/shell/runtime-root variables.\n\n",
    ]

    ordered_scopes = list(SCOPE_TITLES.keys()) + sorted(
        s for s in by_scope.keys() if s not in SCOPE_TITLES
    )

    for scope in ordered_scopes:
        entries = by_scope.get(scope, [])
        if not entries:
            continue
        title = SCOPE_TITLES.get(scope, scope.title())
        lines.append(f"## {title} (`{scope}`)\n\n")
        lines.append("| Variable | Tier | Grammar | Default | Windows-only | Conflict Group | Flags |\n")
        lines.append("| --- | --- | --- | --- | --- | --- | --- |\n")
        for v in entries:
            key = f"`{v['key']}`"
            tier = "`tier1`" if v.get("tier") == "tier1" else "`collect_only`"
            grammar = code_cell(v.get("grammar", ""))
            default = code_cell(v.get("default_value", ""))
            win_only = "Yes" if v.get("windows_only") else "No"
            conflict = code_cell(v.get("conflict_group", ""))
            flags = []
            if v.get("private_path"):
                flags.append("private-path")
            if v.get("nvapi"):
                flags.append("nvapi")
            if v.get("advice_key"):
                flags.append("advice-key")
            flags_cell = ", ".join(f"`{f}`" for f in flags) if flags else "—"
            lines.append(
                f"| {key} | {tier} | {grammar} | {default} | {win_only} | {conflict} | {flags_cell} |\n"
            )
        lines.append("\n")

    return "".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--check",
        action="store_true",
        help="Verify checked-in docs/reference/*.md files match the TOML catalogs without writing.",
    )
    args = parser.parse_args()

    data = collect_data()
    outputs = {
        REF_DIR / "rules.md": render_rules_md(data),
        REF_DIR / "tweaks.md": render_tweaks_md(data),
        REF_DIR / "sources.md": render_sources_md(data),
    }

    if args.check:
        stale: list[Path] = []
        for path, expected in outputs.items():
            if not path.is_file() or path.read_text(encoding="utf-8") != expected:
                stale.append(path)
        if stale:
            print(
                "Generated reference documentation is out of date:\n"
                + "\n".join(f"  - {p.relative_to(ROOT)}" for p in stale)
                + "\nRun: python3 scripts/generate_docs.py",
                file=sys.stderr,
            )
            return 1
        print(f"Generated reference docs are up to date ({len(outputs)} files).")
        return 0

    REF_DIR.mkdir(parents=True, exist_ok=True)
    for path, content in outputs.items():
        path.write_text(content, encoding="utf-8")
        print(f"Wrote {path.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
