"""Phase 0 local translation boundary; no model or user text is stored here."""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys


MAX_TEXT_BYTES = 4096


def translate_local(
    text: str,
    *,
    enabled: bool,
    model_root: Path,
    timeout_seconds: float = 10,
    python_executable: str = sys.executable,
) -> dict[str, str]:
    """Translate only after an explicit enable action, using installed local models."""
    result = {
        "source": text,
        "translation": "",
        "status": "disabled",
        "provider": "argos-local",
        "provenance": "translation",
        "network": "offline",
    }
    if not enabled:
        return result
    if not text.strip() or len(text.encode("utf-8")) > MAX_TEXT_BYTES:
        result["status"] = "invalid_input"
        return result
    if not 0 < timeout_seconds <= 60:
        result["status"] = "invalid_timeout"
        return result

    root = model_root.resolve()
    packages = root / "argos-packages"
    splitter = root / "argos-data" / "argos-translate" / "minisbd" / "en.onnx"
    if not any(packages.glob("translate-en_zh-*/metadata.json")) or not splitter.is_file():
        result["status"] = "offline_model_missing"
        return result

    env = os.environ.copy()
    env.update({
        "XDG_DATA_HOME": str(root / "argos-data"),
        "XDG_CONFIG_HOME": str(root / "argos-config"),
        "XDG_CACHE_HOME": str(root / "argos-cache"),
        "ARGOS_PACKAGES_DIR": str(packages),
        "ARGOS_CHUNK_TYPE": "MINISBD",
        "ARGOS_STANZA_AVAILABLE": "0",
        "ARGOS_DEVICE_TYPE": "cpu",
        "PYTHONIOENCODING": "utf-8",
    })
    try:
        completed = subprocess.run(
            [python_executable, str(Path(__file__).resolve()), "--worker"],
            input=text,
            text=True,
            encoding="utf-8",
            capture_output=True,
            timeout=timeout_seconds,
            env=env,
            check=False,
        )
        if completed.returncode != 0:
            result["status"] = "provider_error"
            return result
        translated = json.loads(completed.stdout)["translation"]
        if not isinstance(translated, str) or not translated.strip():
            result["status"] = "provider_error"
            return result
        result["status"] = "translated"
        result["translation"] = translated
    except subprocess.TimeoutExpired:
        result["status"] = "timeout"
    except (OSError, ValueError, KeyError, TypeError):
        result["status"] = "provider_error"
    return result


def main() -> None:
    parser = argparse.ArgumentParser(description="Explicit local English-to-Chinese translation probe")
    parser.add_argument("--enable", action="store_true", help="run the locally installed model")
    parser.add_argument("--model-root", type=Path, default=Path(".tools"))
    parser.add_argument("--timeout", type=float, default=10)
    parser.add_argument("--worker", action="store_true", help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.worker:
        import argostranslate.translate

        output = argostranslate.translate.translate(sys.stdin.read(), "en", "zh")
        print(json.dumps({"translation": output}, ensure_ascii=True))
        return
    print(json.dumps(translate_local(
        sys.stdin.read(), enabled=args.enable, model_root=args.model_root,
        timeout_seconds=args.timeout,
    ), ensure_ascii=True))


if __name__ == "__main__":
    main()
