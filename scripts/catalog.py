"""Pack exactly the files indexed by the local K-Apps checkout."""
import json
import subprocess
import sys
import zipfile
from pathlib import Path, PurePosixPath

repo = Path(sys.argv[1]).resolve()
target = Path(__file__).resolve().parents[1] / "src-tauri/resources/catalog.zip"

def staged(path):
    return subprocess.check_output(["git", "show", ":" + path], cwd=repo)

def put(name, data):
    archive.writestr(zipfile.ZipInfo(name), data, compress_type=zipfile.ZIP_DEFLATED)

raw = staged("apps.json")
index = json.loads(raw)
with zipfile.ZipFile(target.with_suffix(".tmp"), "w") as archive:
    put("apps.json", raw)
    for app in [index["launcher"], *index["apps"]]:
        for entry in app["files"]:
            name = app["id"] + ".koplugin/" + entry["path"]
            if ".." in PurePosixPath(name).parts or "\\" in name:
                raise ValueError(name)
            content = staged(name)
            if len(content) != entry["size"]:
                raise ValueError(name)
            put(name, content)
target.with_suffix(".tmp").replace(target)
print(target, target.stat().st_size)
