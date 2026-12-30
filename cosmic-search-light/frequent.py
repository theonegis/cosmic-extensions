"""Local Search Light suggestions. Only successful application launches count."""
from dataclasses import replace
import json
import math
import os
from pathlib import Path
import re
import tempfile
import time

from gi.repository import GLib

DEFAULT_COUNT = 7
MAX_COUNT = 50
HALF_LIFE = 7 * 86400


def save(path, text):
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, mode='w', delete=False) as tmp:
        try:
            tmp.write(text)
            tmp.close()
            os.replace(tmp.name, path)
        finally:
            Path(tmp.name).unlink(missing_ok=True)


class FrequentApps:
    def __init__(self, applications, config=None, state=None):
        self.apps = applications
        config = config or Path(GLib.get_user_config_dir())
        state = state or Path(GLib.get_user_state_dir())
        self.setting = config / 'cosmic-search-light/frequent-count'
        self.history = state / 'cosmic-search-light/frequent.json'
        self.pins = config / 'cosmic/com.system76.CosmicAppList/v1/favorites'
        self.count = DEFAULT_COUNT
        try:
            value = int(self.setting.read_text())
            if 0 <= value <= MAX_COUNT:
                self.count = value
        except (OSError, ValueError):
            pass

    def set_count(self, count):
        count = min(MAX_COUNT, max(0, count))
        if count != self.count:
            save(self.setting, f'{count}\n')
            self.count = count

    def records(self):
        try:
            records = json.loads(self.history.read_bytes())
        except (OSError, ValueError, RecursionError):
            return {}
        if not isinstance(records, dict):
            return {}
        scores = {}
        for app_id, entry in records.items():
            if app_id not in self.apps or not isinstance(entry, list) or len(entry) != 2:
                continue
            if all(type(x) in (int, float) and 0 < x < 1e15 for x in entry):
                scores[app_id] = entry
        return scores

    def record(self, app_id):
        if not self.count or app_id not in self.apps:
            return
        now = time.time()
        records = self.records()
        score, last = records.get(app_id, (0, now))
        weight = score * 0.5 ** (max(0, now - last) / HALF_LIFE)
        records[app_id] = (weight + 1, now)
        try:
            save(self.history, json.dumps(records))
        except OSError:
            pass  # The app has already launched. A read-only home must not block it.

    def suggestions(self):
        if not self.count:
            return []
        now = time.time()
        scores = self.records()

        def rank(key):
            # Log of the decayed score keeps the ordering even for very old records.
            score, last = scores[key]
            return math.log2(score) - max(0, now - last) / HALF_LIFE, last

        ordered = sorted(scores, key=rank, reverse=True)
        if len(ordered) < self.count:
            try:
                pins = self.pins.read_text()
            except (OSError, UnicodeError):
                pins = ''
            for name in re.findall(r'"([^"\n]+)"', pins):
                key = name.removesuffix('.desktop') + '.desktop'
                if key in self.apps and key not in ordered:
                    ordered.append(key)
        return [replace(self.apps[key], source='常用应用' if key in scores else '已固定')
                for key in ordered[:self.count]]
