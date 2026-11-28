"""Compare Windows and Linux JSON exports for the same build, independent of addresses."""

import argparse
import json
from pathlib import Path
from typing import TypedDict, cast


class Class(TypedDict):
    fields: dict[str, int]
    parent: str | None
    metadata: list[dict[str, str]]


class Enum(TypedDict):
    alignment: int
    members: dict[str, int]


class Scope(TypedDict):
    classes: dict[str, Class]
    enums: dict[str, Enum]


def module_name(name: str) -> str:
    if name.endswith(".so"):
        return name.removesuffix(".so").removeprefix("lib")
    return name.removesuffix(".dll")


def type_name(name: str) -> str:
    return name.replace("::", "__")


def read_json(path: Path) -> object:
    return cast(object, json.loads(path.read_bytes()))


def symbols(directory: Path, table: str) -> set[tuple[str, str]]:
    modules = cast(dict[str, dict[str, int]], read_json(directory / f"{table}.json"))
    return {(module_name(module), name) for module, values in modules.items() for name in values}


Definition = dict[str, str]
SchemaIndex = dict[tuple[str, str], dict[str, Definition]]


def schema_index(directory: Path) -> SchemaIndex:
    # Keep each owner separate: client and server can define different types with the same name.
    index: SchemaIndex = {}
    files = sorted(directory.glob("*_dll.json")) + sorted(directory.glob("*_so.json"))
    global_scope = directory / "_GlobalTypes.json"
    if global_scope.exists():
        files.append(global_scope)
    if not files:
        raise ValueError(f"no schema JSON exports under {directory}")
    for file in files:
        for module, scope in cast(dict[str, Scope], read_json(file)).items():
            owner = module_name(module)
            for name, cls in scope["classes"].items():
                # Field offsets are ABI-specific. Compare names, parent and unordered metadata.
                content = {
                    "fields": json.dumps(sorted(cls["fields"])),
                    "parent": type_name(cls["parent"] or ""),
                    "metadata": json.dumps(sorted(json.dumps(tag, sort_keys=True) for tag in cls["metadata"])),
                }
                record(index, ("class", type_name(name)), owner, content)
            for name, enum in scope["enums"].items():
                content = {"alignment": str(enum["alignment"]), "members": json.dumps(enum["members"], sort_keys=True)}
                record(index, ("enum", type_name(name)), owner, content)
    return index


def record(index: SchemaIndex, key: tuple[str, str], owner: str, content: Definition) -> None:
    owners = index.setdefault(key, {})
    if owner in owners:
        raise ValueError(f"duplicate normalized {key} in {owner}")
    owners[owner] = content


def report(label: str, differences: list[str], details: bool) -> None:
    print(f"{label}: {len(differences)}")
    if details:
        for difference in sorted(differences):
            print(f"  {difference}")


def compare_definition(label: str, left: Definition, right: Definition, changed: list[str]) -> None:
    differences = [key for key in left if left[key] != right[key]]
    if differences:
        changed.append(f"{label} ({', '.join(differences)})")


def compare_schemas(windows: Path, linux: Path, details: bool) -> None:
    left, right = schema_index(windows), schema_index(linux)
    for kind in ("class", "enum"):
        w = {name for tag, name in left if tag == kind}
        l = {name for tag, name in right if tag == kind}
        print(f"{kind} names: {len(w & l)} shared")
        report("  Windows only", list(w - l), details)
        report("  Linux only", list(l - w), details)
        placement: list[str] = []
        ambiguous: list[str] = []
        changed: list[str] = []
        for name in w & l:
            a, b = left[kind, name], right[kind, name]
            for owner in a.keys() & b.keys():
                compare_definition(f"{owner}: {name}", a[owner], b[owner], changed)
            if a.keys() == b.keys():
                continue
            location = f"{name}: {', '.join(sorted(a))} -> {', '.join(sorted(b))}"
            placement.append(location)
            if len(a) == len(b) == 1:
                compare_definition(location, next(iter(a.values())), next(iter(b.values())), changed)
            else:
                ambiguous.append(location)
        report("  different owners", placement, details)
        report("  ambiguous owner mapping (not inferred)", ambiguous, details)
        report("  content differences in comparable definitions", changed, details)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    _ = parser.add_argument("windows", type=Path)
    _ = parser.add_argument("linux", type=Path)
    _ = parser.add_argument("--details", action="store_true", help="list individual differences")
    args = parser.parse_args()
    windows, linux = cast(Path, args.windows), cast(Path, args.linux)
    details = cast(bool, args.details)
    builds = [cast(dict[str, object], read_json(p / "info.json"))["build_number"] for p in (windows, linux)]
    if not isinstance(builds[0], int) or builds[0] != builds[1]:
        parser.error(f"need matching build numbers, got {builds}")
    print(f"Build {builds[0]} (Windows -> Linux)")
    for table in ("offsets", "buttons", "interfaces"):
        a, b = symbols(windows, table), symbols(linux, table)
        print(f"{table}: {len(a & b)} shared module/name pairs")
        report("  Windows only", [f"{m}: {n}" for m, n in a - b], details)
        report("  Linux only", [f"{m}: {n}" for m, n in b - a], details)
    compare_schemas(windows, linux, details)


if __name__ == "__main__":
    main()
