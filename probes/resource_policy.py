"""Phase 0 MDD resource-key boundary; no dictionary payloads are read here."""

from __future__ import annotations

from dataclasses import dataclass
import re
from urllib.parse import unquote


SOURCE_ID = re.compile(r"[a-z0-9_-]{1,64}\Z")
MAX_URL_BYTES = 2048


@dataclass(frozen=True)
class ResourceResolution:
    status: str
    source_id: str | None = None
    key: str | None = None


def resolve_resource(raw_url: str, source_id: str, allowed_keys: set[str]) -> ResourceResolution:
    """Return only a same-source allowlisted MDD key, never an external URL."""
    if not SOURCE_ID.fullmatch(source_id):
        return ResourceResolution("invalid_source")
    try:
        url_size = len(raw_url.encode("utf-8"))
    except UnicodeEncodeError:
        return ResourceResolution("blocked", source_id)
    if not raw_url or url_size > MAX_URL_BYTES:
        return ResourceResolution("blocked", source_id)
    try:
        decoded = unquote(raw_url, encoding="utf-8", errors="strict")
    except UnicodeDecodeError:
        return ResourceResolution("blocked", source_id)
    if any(ord(char) < 32 or ord(char) == 127 for char in decoded):
        return ResourceResolution("blocked", source_id)
    if any(char in decoded for char in (":", "?", "#", "%")):
        return ResourceResolution("blocked", source_id)
    path = decoded.replace("\\", "/")
    if path.startswith("//"):
        return ResourceResolution("blocked", source_id)
    if path.startswith("/"):
        path = path[1:]
    parts = path.split("/")
    if any(part in ("", ".", "..") for part in parts):
        return ResourceResolution("blocked", source_id)
    key = "/" + "/".join(parts)
    if key not in allowed_keys:
        return ResourceResolution("missing_resource", source_id)
    return ResourceResolution("ready", source_id, key)
