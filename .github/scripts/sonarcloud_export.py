"""Export project-scoped SonarQube Cloud API responses; never export the token."""
import json
import os
import sys
import time
from datetime import datetime, timezone
from pathlib import Path
from urllib.error import HTTPError, URLError
from urllib.parse import urlencode
from urllib.request import Request, build_opener, HTTPRedirectHandler

HOST = "https://sonarcloud.io"
OUT = Path("sonarcloud-export")
PAGE_SIZE = 100
METRICS = (
    "ncloc,lines,files,directories,classes,functions,statements,complexity,"
    "cognitive_complexity,comment_lines,comment_lines_density,coverage,"
    "line_coverage,branch_coverage,lines_to_cover,uncovered_lines,"
    "conditions_to_cover,uncovered_conditions,duplicated_lines,"
    "duplicated_blocks,duplicated_files,duplicated_lines_density,"
    "bugs,vulnerabilities,code_smells,security_hotspots,security_hotspots_reviewed,"
    "reliability_rating,security_rating,sqale_rating,sqale_index,"
    "new_coverage,new_duplicated_lines_density,new_bugs,new_vulnerabilities,"
    "new_code_smells,new_security_hotspots,new_reliability_rating,"
    "new_security_rating,new_maintainability_rating"
).split(",")


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


class ApiError(Exception):
    pass


def request(endpoint, params):
    url = HOST + "/api/" + endpoint + "?" + urlencode(params)
    req = Request(url, headers={
        "Authorization": "Bearer " + os.environ["SONAR_TOKEN"],
        "Accept": "application/json",
    })
    opener = build_opener(NoRedirect())
    for attempt in range(4):
        try:
            with opener.open(req, timeout=40) as response:
                return json.load(response)
        except HTTPError as error:
            if error.code not in (429, 500, 502, 503, 504) or attempt == 3:
                raise ApiError("HTTP " + str(error.code)) from None
        except (URLError, TimeoutError, ValueError):
            if attempt == 3:
                raise ApiError("Network or invalid JSON response") from None
        time.sleep(2 ** attempt)


def pages(fetch, endpoint, params, *, limit=None):
    """Keep raw API pages, including auxiliary fields and pagination metadata."""
    result = []
    page = 1
    while True:
        data = fetch(endpoint, dict(params, p=page, ps=PAGE_SIZE))
        result.append(data)
        paging = data.get("paging")
        if not paging and endpoint == "metrics/search" and {"total", "p", "ps"} <= data.keys():
            paging = {"total": data["total"], "pageIndex": data["p"], "pageSize": data["ps"]}
        if not paging:
            raise ApiError("Missing pagination metadata")
        if "pageIndex" in paging and int(paging["pageIndex"]) != page:
            raise ApiError("Unexpected page index")
        total = int(paging["total"])
        size = int(paging["pageSize"])
        if size <= 0:
            raise ApiError("Invalid page size")
        if page * size >= total:
            return result, True
        if limit is not None and page * size >= limit:
            return result, False
        page += 1


def chunks(values, size=15):
    for start in range(0, len(values), size):
        yield values[start:start + size]


def save(name, value):
    target = OUT / (name + ".json")
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n",
                      encoding="utf-8")


def required_reports_available(manifest):
    """An export is usable only when core data exists for every discovered branch."""
    names = manifest.get("analysed_branches", [])
    required = ["project", "branches"]
    for index, _ in enumerate(names, start=1):
        prefix = "branches/" + str(index).zfill(3) + "/"
        required.extend(prefix + name for name in ("quality-gate", "issues", "security-hotspots"))
        required.extend(prefix + "project-measures-" + str(i)
                        for i in range(1, len(list(chunks(METRICS))) + 1))
    for index, _ in enumerate(manifest.get("analysed_pull_requests", []), start=1):
        prefix = "pull-requests/" + str(index).zfill(3) + "/"
        required.extend(prefix + name for name in ("quality-gate", "issues", "security-hotspots"))
        required.extend(prefix + "project-measures-" + str(i)
                        for i in range(1, len(list(chunks(METRICS))) + 1))
    return bool(names) and all(
        manifest.get("reports", {}).get(name, {}).get("complete") is True
        for name in required
    )


def export():
    OUT.mkdir(parents=True, exist_ok=True)
    token = os.environ.get("SONAR_TOKEN", "")
    project = os.environ.get("SONAR_PROJECT_KEY", "")
    branch = os.environ.get("GITHUB_REF_NAME", "")
    manifest = {
        "exported_at": datetime.now(timezone.utc).isoformat(),
        "project": project, "requested_branch": branch,
        "github_sha": os.environ.get("GITHUB_SHA"),
        "analysis_mode": "SonarCloud automatic analysis; export only",
        "scope": "Project metadata and available analysis data for analysed branches; no raw source or credentials.",
        "reports": {}, "errors": [], "warnings": [],
    }

    def collect(name, endpoint, params, paginated=False, limit=None):
        try:
            if paginated:
                data, complete = pages(request, endpoint, params, limit=limit)
                save(name, {"pages": data, "complete": complete})
            else:
                data, complete = request(endpoint, params), True
                save(name, data)
            manifest["reports"][name] = {"complete": complete}
            if not complete:
                manifest["errors"].append({"report": name, "error": "API result limit reached"})
            return data
        except (ApiError, KeyError, TypeError, ValueError) as error:
            message = str(error) if isinstance(error, ApiError) else "Invalid API response shape"
            manifest["reports"][name] = {"complete": False}
            manifest["errors"].append({"report": name, "error": message})
            return None

    if not token or not project:
        manifest["errors"].append({"report": "configuration", "error": "SONAR_TOKEN or SONAR_PROJECT_KEY missing"})
        save("manifest", manifest)
        return 1

    collect("project", "components/show", {"component": project})
    branch_data = collect("branches", "project_branches/list", {"project": project})
    pr_data = collect("pull-requests", "project_pull_requests/list", {"project": project})
    collect("metric-catalogue", "metrics/search", {}, paginated=True)
    branches = branch_data.get("branches", []) if isinstance(branch_data, dict) else []
    names = [b["name"] for b in branches if b.get("name")]
    github_sha = os.environ.get("GITHUB_SHA")
    pull_requests = pr_data.get("pullRequests", []) if isinstance(pr_data, dict) else []
    manifest["analysed_branches"] = names
    manifest["analysed_pull_requests"] = [
        {"key": pr.get("key"), "branch": pr.get("branch"), "base": pr.get("base"),
         "sha": (pr.get("commit") or {}).get("sha"), "analysis_date": pr.get("analysisDate")}
        for pr in pull_requests
    ]
    manifest["requested_branch_available"] = branch in names
    manifest["requested_pull_request_available"] = any(pr.get("branch") == branch for pr in pull_requests)
    manifest["requested_sha"] = github_sha
    manifest["security_acceptance_implied"] = False
    for index, pr in enumerate(pull_requests, start=1):
        prefix = "pull-requests/" + str(index).zfill(3) + "/"
        save(prefix + "identity", pr)
        key = pr.get("key")
        if not isinstance(key, str) or not key:
            manifest["errors"].append({"report": prefix + "identity", "error": "Missing pull request key"})
            continue
        selector = {"pullRequest": key}
        collect(prefix + "quality-gate", "qualitygates/project_status", dict(selector, projectKey=project))
        collect(prefix + "issues", "issues/search", dict(selector, componentKeys=project, additionalFields="_all"), True, 10000)
        collect(prefix + "security-hotspots", "hotspots/search", dict(selector, projectKey=project), True)
        for number, group in enumerate(chunks(METRICS), start=1):
            params = dict(selector, component=project, metricKeys=",".join(group))
            collect(prefix + "project-measures-" + str(number), "measures/component", params)
    for index, name in enumerate(names, start=1):
        prefix = "branches/" + str(index).zfill(3) + "/"
        save(prefix + "branch", {"name": name})
        selector = {"branch": name}
        collect(prefix + "quality-gate", "qualitygates/project_status", dict(selector, projectKey=project))
        collect(prefix + "issues", "issues/search", dict(selector, componentKeys=project, additionalFields="_all"), True, 10000)
        hotspots = collect(prefix + "security-hotspots", "hotspots/search", dict(selector, projectKey=project), True)
        if hotspots:
            for page in hotspots:
                for item in page.get("hotspots", []):
                    key = item.get("key")
                    if key and all(c.isalnum() or c in "-_" for c in key):
                        collect(prefix + "hotspot-details/" + key, "hotspots/show", {"hotspot": key})
        collect(prefix + "components", "components/tree", dict(selector, component=project), True)
        collect(prefix + "analysis-history", "project_analyses/search", dict(selector, project=project), True)
        for number, group in enumerate(chunks(METRICS), start=1):
            params = dict(selector, component=project, metricKeys=",".join(group))
            collect(prefix + "project-measures-" + str(number), "measures/component", params)
            collect(prefix + "component-measures-" + str(number), "measures/component_tree", params, True)
        history_metrics = ["ncloc", "coverage", "duplicated_lines_density", "bugs",
                           "vulnerabilities", "code_smells", "complexity", "security_hotspots"]
        collect(prefix + "metric-history", "measures/search_history",
                dict(selector, component=project, metrics=",".join(history_metrics)), True)

    # An analysis may change while its pages are being read. Preserve the reports,
    # but do not label them as evidence for an exact revision if that happens.
    branch_after = collect("branches-after", "project_branches/list", {"project": project})
    pr_after = collect("pull-requests-after", "project_pull_requests/list", {"project": project})
    stable = (isinstance(branch_data, dict) and isinstance(pr_data, dict)
              and branch_after == branch_data and pr_after == pr_data)
    manifest["analysis_identity_stable"] = stable
    matching = any(b.get("name") == branch and (b.get("commit") or {}).get("sha") == github_sha
                   for b in branches) or any(
        pr.get("branch") == branch and (pr.get("commit") or {}).get("sha") == github_sha
        for pr in pull_requests)
    manifest["requested_revision_analysed"] = bool(github_sha and matching and stable)
    manifest["evidence_verdict"] = (
        "fresh_for_requested_revision" if manifest["requested_revision_analysed"]
        else "stale_or_other_branch_only"
    )
    if not stable:
        manifest["errors"].append({"report": "analysis-identity", "error": "Analysis changed or identity unavailable during export"})
    if not manifest["requested_revision_analysed"]:
        manifest["warnings"].append({"report": "requested-revision", "warning": "No stable analysis for the exact requested branch and revision."})
    manifest["complete"] = not manifest["errors"] and bool(names)
    manifest["core_reports_available"] = required_reports_available(manifest)
    save("manifest", manifest)
    for entry in manifest["errors"]:
        print("::warning::" + entry["report"] + ": " + entry["error"])
    for entry in manifest["warnings"]:
        print("::warning::" + entry["warning"])
    print("SonarCloud export: " + str(len(manifest["reports"])) + " reports, "
          + str(len(manifest["errors"])) + " incomplete or unavailable sections.")
    if not manifest["core_reports_available"]:
        print("::error::Required SonarCloud data unavailable; inspect manifest.json.")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(export())
