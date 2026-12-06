#!/usr/bin/env python3
"""OpenAPI 漂移之外，拒绝删除接口和收紧既有请求/响应契约。"""
import argparse
import copy
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
VERBS = {"get", "post", "put", "patch", "delete", "head", "options"}


def compatible(old, new):
    errors = []
    def canonical(value):
        if isinstance(value, dict):
            return {
                key: sorted((canonical(item) for item in sub), key=lambda item: json.dumps(item, sort_keys=True))
                if key in ("oneOf", "anyOf", "allOf") and isinstance(sub, list)
                else canonical(sub)
                for key, sub in value.items()
            }
        if isinstance(value, list):
            return [canonical(item) for item in value]
        return value

    def resolve(schema, document):
        if not isinstance(schema, dict) or "$ref" not in schema:
            return schema
        ref = schema["$ref"]
        if not ref.startswith("#/"):
            raise ValueError("外部 schema 引用不能用于离线契约比较")
        result = document
        for part in ref[2:].split("/"):
            result = result[part.replace("~1", "/").replace("~0", "~")]
        return result

    visited = set()
    def schema(before, after, direction, location):
        previous_ref = before if isinstance(before, dict) and set(before) == {"$ref"} else None
        before, after = resolve(before, old), resolve(after, new)
        if not isinstance(before, dict) or not isinstance(after, dict):
            if before != after: errors.append(f"{location}: 布尔 schema 变化")
            return
        identity = (id(before), id(after), direction)
        if identity in visited:
            return
        visited.add(identity)
        # A previous object remains valid in oneOf if exactly its original branch
        # accepts it. A closed sibling that forbids an old required key cannot overlap.
        if (direction == "request" and previous_ref and before.get("type") == "object"
                and "oneOf" in after and set(after) <= {"oneOf", "description", "title"}):
            branches = after["oneOf"]
            required = set(before.get("required", []))
            others = [resolve(branch, new) for branch in branches if branch != previous_ref]
            if branches.count(previous_ref) == 1 and all(
                isinstance(other, dict) and other.get("type") == "object"
                and other.get("additionalProperties") is False and "patternProperties" not in other
                and required.difference(other.get("properties", {})) for other in others
            ):
                schema(before, previous_ref, direction, location)
                return
        btypes, atypes = before.get("type"), after.get("type")
        if btypes != atypes:
            errors.append(f"{location}: 类型变化 {btypes} → {atypes}")
        if "enum" in before:
            if "enum" not in after:
                if direction == "response":
                    errors.append(f"{location}: 响应 enum 约束丢失")
            else:
                left, right = (before["enum"], after["enum"]) if direction == "request" else (after["enum"], before["enum"])
                if not all(value in right for value in left):
                    errors.append(f"{location}: enum 不兼容")
        elif "enum" in after and direction == "request":
            errors.append(f"{location}: 新请求 enum 约束")
        breq, areq = set(before.get("required", [])), set(after.get("required", []))
        if (areq - breq if direction == "request" else breq - areq):
            errors.append(f"{location}: 必填字段不兼容")
        for key, field in before.get("properties", {}).items():
            target = after.get("properties", {}).get(key)
            if target is None:
                errors.append(f"{location}.{key}: 字段删除")
            else:
                schema(field, target, direction, f"{location}.{key}")
        if "items" in before:
            if "items" not in after:
                errors.append(f"{location}: items 丢失")
            else:
                schema(before["items"], after["items"], direction, location + "[]")
        for key in ("oneOf", "anyOf", "allOf"):
            if (key in before) != (key in after):
                errors.append(f"{location}: {key} 约束变化，需人工确认新契约版本")
            elif key in before:
                left_items = before[key]
                right_items = after[key]
                if isinstance(left_items, list) and isinstance(right_items, list):
                    left_sorted = sorted(left_items, key=lambda item: json.dumps(canonical(item), sort_keys=True))
                    right_sorted = sorted(right_items, key=lambda item: json.dumps(canonical(item), sort_keys=True))
                    if [canonical(item) for item in left_sorted] != [canonical(item) for item in right_sorted]:
                        errors.append(f"{location}: {key} 约束变化，需人工确认新契约版本")
                    else:
                        for i, (left, right) in enumerate(zip(left_sorted, right_sorted)):
                            schema(left, right, direction, f"{location}.{key}[{i}]")
                elif left_items != right_items:
                    errors.append(f"{location}: {key} 约束变化，需人工确认新契约版本")
        for key in ("not", "additionalProperties", "pattern", "format", "minimum", "maximum", "minLength", "maxLength"):
            if before.get(key) != after.get(key):
                errors.append(f"{location}: {key} 约束变化，需人工确认新契约版本")

    def content(before, after, direction, location):
        for mime, value in before.items():
            if mime not in after:
                errors.append(f"{location}: {mime} 删除")
            elif "schema" in value:
                schema(value["schema"], after[mime].get("schema", {}), direction, location)

    for path, item in old.get("paths", {}).items():
        for method in VERBS & item.keys():
            location = f"{method.upper()} {path}"
            target = new.get("paths", {}).get(path, {}).get(method)
            if not target:
                errors.append(f"{location}: 接口删除")
                continue
            operation = item[method]
            def parameters(document, path_item, op):
                result = {}
                for value in path_item.get('parameters', []) + op.get('parameters', []):
                    p = resolve(value, document)
                    result[(p['in'], p['name'])] = p
                return result
            parameters = parameters(old, item, operation)
            new_parameters = {}
            for value in new['paths'][path].get('parameters', []) + target.get('parameters', []):
                p = resolve(value, new)
                new_parameters[(p['in'],p['name'])] = p
            if operation.get('security', old.get('security', [])) != target.get('security', new.get('security', [])):
                errors.append(f"{location}: 认证要求变化")
            for key, parameter in parameters.items():
                if key not in new_parameters:
                    errors.append(f"{location}: 参数 {key} 删除")
                else:
                    if not parameter.get("required") and new_parameters[key].get("required"):
                        errors.append(f"{location}: 参数 {key} 变为必填")
                    schema(parameter.get("schema", {}), new_parameters[key].get("schema", {}), "request", location + str(key))
            for key, parameter in new_parameters.items():
                if key not in parameters and parameter.get("required"):
                    errors.append(f"{location}: 新必填参数 {key}")
            before_body, after_body = resolve(operation.get("requestBody", {}), old), resolve(target.get("requestBody", {}), new)
            if not before_body.get("required") and after_body.get("required"):
                errors.append(f"{location}: requestBody 变为必填")
            content(before_body.get("content", {}), after_body.get("content", {}), "request", location + " request")
            for code, response in operation.get("responses", {}).items():
                if code not in target.get("responses", {}):
                    errors.append(f"{location}: 响应状态 {code} 删除")
                else:
                    content(resolve(response, old).get("content", {}), resolve(target["responses"][code], new).get("content", {}), "response", location + " " + code)
    return errors


def retired_contract(release, candidate, record):
    """Project only the recorded removals out of this immutable release contract."""
    expected = copy.deepcopy(release)
    for entry in record['operations']:
        path, method = entry['path'], entry['method']
        operation = expected['paths'].get(path, {}).get(method, {})
        if method not in VERBS or operation.get('operationId') != entry['operationId']:
            raise ValueError(f'退役记录与基线操作不符：{method.upper()} {path}')
        if method in candidate['paths'].get(path, {}):
            raise ValueError(f'已登记退役的操作仍在契约中：{method.upper()} {path}')
        del expected['paths'][path][method]

    for entry in record['properties']:
        name, field = entry['schema'], entry['name']
        schema = expected['components']['schemas'].get(name, {})
        target = candidate['components']['schemas'].get(name)
        if field not in schema.get('properties', {}) or target is None:
            raise ValueError(f'退役记录缺少对应的 schema 或基线字段：{name}.{field}')
        if field in target.get('properties', {}) or field in target.get('required', []):
            raise ValueError(f'已登记退役的字段仍在契约中：{name}.{field}')
        del schema['properties'][field]
        if field in schema.get('required', []):
            schema['required'].remove(field)
    return expected


def contract_at(commit):
    data = subprocess.check_output(['git', 'show', f'{commit}:docs/api/openapi.json'], cwd=ROOT)
    return json.loads(data)


def release_baseline():
    record = json.loads((ROOT / 'docs/api/v1.0.0-retirements.json').read_text())
    ref = f"refs/tags/{record['tag']}^{{commit}}"
    commit = subprocess.check_output(['git', 'rev-parse', '--verify', ref], cwd=ROOT, text=True).strip()
    if commit != record['commit']:
        raise ValueError(f"发布标签与退役记录的固定提交不符：{record['tag']}")
    return contract_at(commit), record


def main():
    parser = argparse.ArgumentParser()
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--baseline")
    source.add_argument("--base-ref")
    parser.add_argument("--check-retirements", action="store_true",
                        help="核对 v1.0.0 的逐项退役记录及其余契约，可与 PR 基线一并检查")
    parser.add_argument("--validate", action="store_true")
    args = parser.parse_args()
    new = json.loads((ROOT / "docs/api/openapi.json").read_text())
    identifiers = set()
    def validate(value):
        if isinstance(value, dict):
            if '$ref' in value:
                ref = value['$ref']
                if not ref.startswith('#/'): raise ValueError('契约只能含本地引用')
                target = new
                for part in ref[2:].split('/'): target = target[part.replace('~1','/').replace('~0','~')]
            for item in value.values(): validate(item)
        elif isinstance(value, list):
            for item in value: validate(item)
    validate(new)
    for path, item in new.get('paths', {}).items():
        for method in VERBS & item.keys():
            operation_id = item[method].get('operationId')
            if not operation_id or operation_id in identifiers: raise ValueError('operationId 缺失或重复：'+str(operation_id))
            identifiers.add(operation_id)
    if args.validate:
        print('PASS OpenAPI 本地引用与唯一 operationId')
        if not (args.baseline or args.base_ref or args.check_retirements):
            return
    release = None
    errors = []
    if args.check_retirements:
        release, record = release_baseline()
        expected = retired_contract(release, new, record)
        errors.extend(compatible(expected, new))
    old = None
    if args.baseline:
        old = json.loads(pathlib.Path(args.baseline).read_text())
    elif args.base_ref:
        subprocess.run(["git", "cat-file", "-e", args.base_ref + "^{commit}"], cwd=ROOT, check=True, capture_output=True)
        result = subprocess.run(["git", "show", f"{args.base_ref}:docs/api/openapi.json"], cwd=ROOT, capture_output=True, text=True)
        if result.returncode:
            print("基线没有 OpenAPI 文件（首次引入契约）")
        else:
            old = json.loads(result.stdout)
    elif not args.check_retirements:
        raise SystemExit("需要 --baseline、--base-ref 或 --check-retirements")
    # Other PR bases retain the ordinary compatibility check, including APIs
    # introduced after the release. Only the exact release contract is covered.
    if old is not None and old != release:
        errors.extend(compatible(old, new))
    for error in errors:
        print("FAIL " + error, file=sys.stderr)
    if errors:
        raise SystemExit(1)
    print("PASS OpenAPI 向后兼容性检查")


if __name__ == "__main__":
    try:
        main()
    except ValueError as error:
        raise SystemExit(str(error)) from error
