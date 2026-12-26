"""Validate the agent capability matrix and its generated Markdown block.

The matrix is the source of truth for `docs/architecture/agent-capability-matrix.md`.
Run without arguments to validate the repository:

    python scripts/capability-matrix/check_matrix.py

After editing `matrix.json`, refresh the generated block in the document with:

    python scripts/capability-matrix/check_matrix.py --update-docs
"""

from __future__ import annotations

import argparse
from collections import Counter
import json
from pathlib import Path
import re
import sys

REPO_ROOT = Path(__file__).resolve().parents[2]
MATRIX_RELATIVE = Path("scripts/capability-matrix/matrix.json")
DOCS_RELATIVE = Path("docs/architecture/agent-capability-matrix.md")

BEGIN_MARKER = "<!-- capability-matrix:generated:start -->"
END_MARKER = "<!-- capability-matrix:generated:end -->"

AGENT_IDS = ("codex", "opencode", "cursor", "copilot", "antigravity")
CAPABILITIES = ("observe", "start", "resume", "message", "interrupt", "approve")
STATUSES = ("verified", "limited", "unavailable", "unverified")

SEMVER = re.compile(r"^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$")
DATE = re.compile(r"^\d{4}-\d{2}-\d{2}$")

FORBIDDEN_PATTERNS = (
    (r"[A-Za-z]:\\Users\\", "Windows user-profile path"),
    (r"[A-Za-z]:/Users/", "Windows user-profile path"),
    (r"/Users/[A-Za-z0-9._-]+", "macOS user-profile path"),
    (r"/home/[A-Za-z0-9._-]+", "Linux user-profile path"),
    (r"AppData\\Local\\Temp", "temporary user path"),
    (r"AppData/Local/Temp", "temporary user path"),
    (r"server password", "server credential label"),
    (r"installation[_-]?id", "Codex installation identifier field"),
    (r"serverName", "Codex remote-control server-name field"),
    (r"Authorization:\s*Basic", "HTTP Basic credential"),
    (r"\bopencode:[^\s`]+", "Basic auth credential"),
    (r"\b(?:ses|msg|per)_[A-Za-z0-9]{12,}\b", "OpenCode resource identifier"),
    (r"\b(?:password|passwd|secret|api[_-]?key|access[_-]?token)\s*[:=]\s*[A-Za-z0-9._~+/-]{6,}",
     "credential assignment"),
    (r"\bBearer\s+[A-Za-z0-9._~+/-]{10,}", "bearer credential"),
    (r"\bsk-[A-Za-z0-9_-]{20,}\b", "API secret key"),
    (r"BEGIN (?:RSA |OPENSSH |EC )?PRIVATE KEY", "private key"),
    (r"\bgh[pousr]_[A-Za-z0-9]{20,}\b", "GitHub token"),
    (r"\b(?:DESKTOP|LAPTOP|WIN|PC)-[A-Z0-9]*[0-9][A-Z0-9]*\b", "Windows hostname"),
    (r"\b[a-z0-9][a-z0-9-]*\.local\b", "mDNS hostname"),
)


class MatrixError(ValueError):
    """Raised when the matrix or its documentation violates the contract."""


def _require(condition, message):
    if not condition:
        raise MatrixError(message)


def _text(value, field, minimum=1):
    _require(isinstance(value, str) and len(value.strip()) >= minimum,
             f"{field} must be a string of at least {minimum} characters")
    return value.strip()


def _relative_path(value, field):
    text = _text(value, field)
    path = Path(text)
    _require(not path.is_absolute() and ".." not in path.parts,
             f"{field} must be a repository-relative path")
    return path


def _check_forbidden(text, label):
    for pattern, description in FORBIDDEN_PATTERNS:
        if re.search(pattern, text, flags=re.IGNORECASE):
            raise MatrixError(f"{label} contains forbidden content: {description}")


def _iter_strings(value):
    if isinstance(value, str):
        yield value
    elif isinstance(value, dict):
        for key, item in value.items():
            if isinstance(key, str):
                yield key
            yield from _iter_strings(item)
    elif isinstance(value, list):
        for item in value:
            yield from _iter_strings(item)


def load_matrix(path):
    try:
        return json.loads(Path(path).read_text(encoding="utf-8"))
    except json.JSONDecodeError as error:
        raise MatrixError(f"Invalid JSON in {path}: {error}") from error


def _validate_surface(surface, agent_id):
    _require(isinstance(surface, dict), f"{agent_id}.surface must be an object")
    for key in ("id", "name", "kind", "install_evidence"):
        _text(surface.get(key), f"{agent_id}.surface.{key}")
    _require(surface.get("installed") is True, f"{agent_id}.surface.installed must be true")
    version = _text(surface.get("version"), f"{agent_id}.surface.version")
    _require(SEMVER.fullmatch(version), f"{agent_id}.surface.version is not a version: {version!r}")
    if "host" in surface:
        _text(surface["host"], f"{agent_id}.surface.host")
    if "components" in surface:
        components = surface["components"]
        _require(isinstance(components, list) and components,
                 f"{agent_id}.surface.components must be a non-empty list")
        for index, component in enumerate(components):
            _require(isinstance(component, dict),
                     f"{agent_id}.surface.components[{index}] must be an object")
            _text(component.get("name"), f"{agent_id}.surface.components[{index}].name")
            component_version = _text(
                component.get("version"), f"{agent_id}.surface.components[{index}].version")
            _require(SEMVER.fullmatch(component_version),
                     f"{agent_id}.surface.components[{index}].version is invalid")


def validate_matrix(matrix, root=REPO_ROOT):
    """Validate matrix structure, statuses, evidence, fallbacks and scenario links."""
    root = Path(root)
    _require(isinstance(matrix, dict), "matrix must be a JSON object")
    _require(matrix.get("schema_version") == 1, "matrix.schema_version must be 1")
    _require(matrix.get("issue") == "OUM-35", "matrix.issue must be OUM-35")
    _text(matrix.get("platform"), "matrix.platform")
    verified_on = _text(matrix.get("verified_on"), "matrix.verified_on")
    _require(DATE.fullmatch(verified_on), "matrix.verified_on must be YYYY-MM-DD")

    discovery_rel = _relative_path(matrix.get("discovery_script"), "matrix.discovery_script")
    scenario_rel = _relative_path(matrix.get("scenario_script"), "matrix.scenario_script")
    _require((root / discovery_rel).is_file(),
             f"Missing discovery script: {discovery_rel.as_posix()}")
    scenario_path = root / scenario_rel
    _require(scenario_path.is_file(), f"Missing scenario script: {scenario_rel.as_posix()}")
    scenario_text = scenario_path.read_text(encoding="utf-8")

    rubric = matrix.get("status_rubric")
    _require(isinstance(rubric, dict) and set(rubric) == set(STATUSES),
             "matrix.status_rubric must define exactly: " + ", ".join(STATUSES))
    for status in STATUSES:
        _text(rubric[status], f"matrix.status_rubric.{status}", minimum=20)

    definitions = matrix.get("capability_definitions")
    _require(isinstance(definitions, dict) and set(definitions) == set(CAPABILITIES),
             "matrix.capability_definitions must define exactly: " + ", ".join(CAPABILITIES))
    for capability in CAPABILITIES:
        _text(definitions[capability], f"matrix.capability_definitions.{capability}", minimum=15)

    agents = matrix.get("agents")
    _require(isinstance(agents, list) and len(agents) == len(AGENT_IDS),
             f"matrix.agents must contain exactly {len(AGENT_IDS)} agents")
    seen = []
    for index, agent in enumerate(agents):
        _require(isinstance(agent, dict), f"matrix.agents[{index}] must be an object")
        agent_id = _text(agent.get("id"), f"matrix.agents[{index}].id")
        _require(agent_id in AGENT_IDS, f"Unknown agent id: {agent_id!r}")
        _require(agent_id not in seen, f"Duplicate agent id: {agent_id!r}")
        seen.append(agent_id)
        _text(agent.get("name"), f"{agent_id}.name")

        _validate_surface(agent.get("surface"), agent_id)

        absent = agent.get("absent_surfaces", [])
        _require(isinstance(absent, list), f"{agent_id}.absent_surfaces must be a list")
        for item in absent:
            _text(item, f"{agent_id}.absent_surfaces[]", minimum=10)

        capabilities = agent.get("capabilities")
        _require(isinstance(capabilities, dict) and set(capabilities) == set(CAPABILITIES),
                 f"{agent_id}.capabilities must define exactly: " + ", ".join(CAPABILITIES))
        for capability in CAPABILITIES:
            entry = capabilities[capability]
            field = f"{agent_id}.capabilities.{capability}"
            _require(isinstance(entry, dict), f"{field} must be an object")
            status = entry.get("status")
            _require(status in STATUSES, f"{field}.status is invalid: {status!r}")
            _text(entry.get("evidence"), f"{field}.evidence", minimum=20)
            _text(entry.get("fallback"), f"{field}.fallback", minimum=10)

        scenario = agent.get("scenario")
        _require(isinstance(scenario, dict), f"{agent_id}.scenario must be an object")
        _require(scenario.get("agent") == agent_id,
                 f"{agent_id}.scenario.agent must match the agent id")
        _text(scenario.get("probe"), f"{agent_id}.scenario.probe", minimum=15)
        _text(scenario.get("isolation"), f"{agent_id}.scenario.isolation", minimum=10)
        _require(re.search(rf"\b{re.escape(agent_id)}\b", scenario_text) is not None,
                 f"Scenario script does not implement agent {agent_id!r}")

    _require(seen == list(AGENT_IDS),
             "Agent order must be: " + ", ".join(AGENT_IDS))

    for text in _iter_strings(matrix):
        _check_forbidden(text, "matrix.json")
    return matrix


def _cell(value):
    return " ".join(str(value).split()).replace("|", "\\|")


def _version_label(surface):
    label = f"`{surface['version']}`"
    if surface.get("host"):
        label += f" (host {surface['host']})"
    return label


def render_markdown(matrix):
    """Render the deterministic matrix block embedded in the architecture document."""
    lines = [
        "### Capability overview",
        "",
        "| Agent | Surface | Version | " + " | ".join(CAPABILITIES) + " |",
        "| --- | --- | --- | " + " | ".join("---" for _ in CAPABILITIES) + " |",
    ]
    totals = Counter()
    for agent in matrix["agents"]:
        surface = agent["surface"]
        cells = []
        for capability in CAPABILITIES:
            status = agent["capabilities"][capability]["status"]
            totals[status] += 1
            cells.append(f"`{status}`")
        lines.append(
            f"| {_cell(agent['name'])} | {_cell(surface['name'])} | {_version_label(surface)} | "
            + " | ".join(cells) + " |"
        )
    total_ratings = sum(totals.values())
    summary = ", ".join(f"{status} {totals[status]}" for status in STATUSES)
    lines.extend([
        "",
        f"Totals: {len(matrix['agents'])} installed surfaces, {total_ratings} ratings "
        f"({summary}).",
        "",
    ])

    for agent in matrix["agents"]:
        surface = agent["surface"]
        lines.extend([f"### {agent['name']} — {_cell(surface['name'])}", ""])
        meta = [f"Version: {_version_label(surface)}"]
        if surface.get("components"):
            components = ", ".join(
                f"{_cell(component['name'])} `{component['version']}`"
                for component in surface["components"]
            )
            meta.append(f"components: {components}")
        meta.append(f"surface kind: `{surface['kind']}`")
        lines.extend(["; ".join(meta) + ".", ""])
        lines.append(f"Installed: {_cell(surface['install_evidence'])}")
        if agent.get("absent_surfaces"):
            lines.append("")
            lines.append("Absent or untested surfaces: " + "; ".join(
                _cell(item) for item in agent["absent_surfaces"]) + ".")
        lines.extend([
            "",
            "| Capability | Status | Evidence | Fallback |",
            "| --- | --- | --- | --- |",
        ])
        for capability in CAPABILITIES:
            entry = agent["capabilities"][capability]
            lines.append(
                f"| `{capability}` | `{entry['status']}` | {_cell(entry['evidence'])} | "
                f"{_cell(entry['fallback'])} |"
            )
        lines.extend([
            "",
            f"Probe: {_cell(agent['scenario']['probe'])} Isolation: "
            f"{_cell(agent['scenario']['isolation'])}",
            "",
            "Reproduce: `powershell -NoProfile -ExecutionPolicy Bypass -File "
            f"{matrix['scenario_script']} -Agent {agent['id']}`",
            "",
        ])
    return "\n".join(lines).rstrip() + "\n"


def render_block(matrix):
    return f"{BEGIN_MARKER}\n{render_markdown(matrix).rstrip()}\n{END_MARKER}"


def _extract_block(docs_text, docs_label):
    _require(docs_text.count(BEGIN_MARKER) == 1,
             f"{docs_label} must contain exactly one {BEGIN_MARKER}")
    _require(docs_text.count(END_MARKER) == 1,
             f"{docs_label} must contain exactly one {END_MARKER}")
    start = docs_text.index(BEGIN_MARKER) + len(BEGIN_MARKER)
    end = docs_text.index(END_MARKER)
    _require(start <= end, f"{docs_label} has markers in the wrong order")
    return docs_text[start:end]


def validate_docs(matrix, docs_path=REPO_ROOT / DOCS_RELATIVE, root=REPO_ROOT):
    """Validate that the document block matches matrix.json and leaks nothing."""
    docs_path = Path(docs_path)
    _require(docs_path.is_file(), f"Missing capability matrix document: {docs_path}")
    docs_text = docs_path.read_text(encoding="utf-8")
    _check_forbidden(docs_text, docs_path.name)
    block = _extract_block(docs_text, docs_path.name)
    expected = render_markdown(matrix)
    if block.strip() != expected.strip():
        raise MatrixError(
            f"{docs_path.name} is out of sync with matrix.json; run "
            "`python scripts/capability-matrix/check_matrix.py --update-docs`"
        )
    return docs_text


def update_docs(matrix, docs_path=REPO_ROOT / DOCS_RELATIVE):
    docs_path = Path(docs_path)
    docs_text = docs_path.read_text(encoding="utf-8")
    _check_forbidden(docs_text, docs_path.name)
    _extract_block(docs_text, docs_path.name)
    start = docs_text.index(BEGIN_MARKER) + len(BEGIN_MARKER)
    end = docs_text.index(END_MARKER)
    updated = docs_text[:start] + "\n" + render_markdown(matrix).rstrip() + "\n" + docs_text[end:]
    docs_path.write_bytes(updated.encode("utf-8"))
    return updated


def _summary(matrix):
    counts = Counter(
        entry["status"]
        for agent in matrix["agents"]
        for entry in agent["capabilities"].values()
    )
    ratings = sum(counts.values())
    details = ", ".join(f"{status}={counts[status]}" for status in STATUSES)
    return (f"OK: {len(matrix['agents'])} agents, {ratings} capability ratings "
            f"({details}); docs in sync.")


def main(argv=None):
    parser = argparse.ArgumentParser(
        description="Validate the agent capability matrix and its generated docs block.")
    parser.add_argument("--root", type=Path, default=REPO_ROOT,
                        help="Repository root (defaults to the checkout containing this script).")
    parser.add_argument("--update-docs", action="store_true",
                        help="Regenerate the marked block in the architecture document.")
    args = parser.parse_args(argv)
    root = args.root.resolve()
    try:
        matrix = validate_matrix(load_matrix(root / MATRIX_RELATIVE), root)
        if args.update_docs:
            update_docs(matrix, root / DOCS_RELATIVE)
        validate_docs(matrix, root / DOCS_RELATIVE, root)
    except (OSError, MatrixError) as error:
        print(f"ERROR: {error}", file=sys.stderr)
        return 1
    print(_summary(matrix))
    return 0


if __name__ == "__main__":
    sys.exit(main())
