# SPDX-License-Identifier: GPL-3.0-or-later
"""Übersetzt die Sprachdateien von Display Engine mit einer lokalen KI (Magnitude oder Ollama).

Das Skript schickt die Texte in kleinen Paketen an das Modell, prüft jede Antwort
(Schlüssel, Platzhalter, Uhr-Listen) und speichert nach jedem Paket. Bricht es ab, macht ein
neuer Start dort weiter. Was das Modell nach mehreren Versuchen nicht richtig liefert, bleibt
leer (die App zeigt dort Englisch) und steht am Ende in der Liste.

Aufruf (im Ordner des Repositorys):

    python tools/translate.py                     # alle Sprachen nacheinander (Magnitude)
    python tools/translate.py --lang fr ja        # nur diese
    python tools/translate.py --backend ollama --model qwen3.6:35b-a3b
    python tools/translate.py --redo              # alles neu übersetzen
    python tools/translate.py --list-models

Magnitude: Adresse http://127.0.0.1:10100/inference/v1 (OpenAI-kompatibel). Den API-Schlüssel
nimmt das Skript aus MAGNITUDE_API_KEY, aus tools/translate.key (von Git ignoriert, nie
einchecken) oder aus der Konfiguration von Magnitude (~/.magnitude/config.json).

Danach prüfen:  cargo test --offline -p de-ui --test i18n   und   cargo test --offline -p de-setup
Nur Python 3.9+ nötig, keine Pakete.
"""

import argparse
import json
import re
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CRATES = [ROOT / "crates" / "de-ui" / "lang", ROOT / "crates" / "de-setup" / "lang"]

LANGS = {
    "es": "Spanish (Spain), informal 'tú'",
    "fr": "French, formal 'vous'",
    "it": "Italian, informal 'tu'",
    "ja": "Japanese, neutral-polite like Windows",
    "ko": "Korean, neutral-polite like Windows",
    "nl": "Dutch, informal 'je'",
    "pl": "Polish, informal 'ty'",
    "pt-BR": "Brazilian Portuguese, informal 'você'",
    "ru": "Russian, neutral like Windows",
    "tr": "Turkish, informal 'sen'",
    "zh-CN": "Simplified Chinese (mainland), neutral like Windows",
    "zh-TW": "Traditional Chinese (Taiwan), neutral like Windows",
}

PREFERRED_MODELS = ["qwen3.6:35b-a3b", "qwen3.6:35b", "qwen3.8:27b-mtp-q4_K_M"]

MAGNITUDE = "http://127.0.0.1:10100/inference/v1"
OLLAMA = "http://localhost:11434"


class Backend:
    """Magnitude (OpenAI-kompatibel, mit Schlüssel) oder Ollama."""

    def __init__(self, kind, host, key):
        self.kind, self.host, self.key = kind, host.rstrip("/"), key

    def headers(self):
        h = {"Content-Type": "application/json"}
        if self.key:
            h["Authorization"] = "Bearer " + self.key
        return h

    def models(self):
        if self.kind == "ollama":
            return [m["name"] for m in http(f"{self.host}/api/tags", timeout=10).get("models", [])]
        return [m["id"] for m in http(f"{self.host}/models", timeout=10, headers=self.headers())
                .get("data", [])]

    def chat(self, model, messages):
        if self.kind == "ollama":
            body = {
                "model": model, "stream": False, "format": "json", "think": False,
                "options": {"temperature": 0.2, "num_ctx": 16384}, "messages": messages,
            }
            try:
                return http(f"{self.host}/api/chat", body)["message"]["content"]
            except urllib.error.HTTPError as e:
                if e.code != 400:
                    raise
                body.pop("think")  # ältere Ollama-Versionen kennen "think" nicht
                return http(f"{self.host}/api/chat", body)["message"]["content"]
        body = {
            "model": model, "messages": messages, "temperature": 0.2, "max_tokens": 8192,
            "response_format": {"type": "json_object"}, "reasoning_effort": "none",
        }
        try:
            r = http(f"{self.host}/chat/completions", body, headers=self.headers())
        except urllib.error.HTTPError as e:
            if e.code != 400:
                raise
            for k in ("reasoning_effort", "response_format"):
                body.pop(k)
            r = http(f"{self.host}/chat/completions", body, headers=self.headers())
        return r["choices"][0]["message"].get("content") or ""


def magnitude_key():
    import os
    if os.environ.get("MAGNITUDE_API_KEY"):
        return os.environ["MAGNITUDE_API_KEY"].strip()
    f = Path(__file__).with_name("translate.key")
    if f.is_file():
        return f.read_text(encoding="utf-8").strip()
    try:
        cfg = json.loads((Path.home() / ".magnitude" / "config.json").read_text(encoding="utf-8"))
        return (cfg.get("network") or {}).get("apiKey") or None
    except (OSError, json.JSONDecodeError):
        return None

SYSTEM = """You translate the user interface of "Display Engine", a Windows app for small USB
displays inside PC cases (sensor values like CPU temperature, clocks, themes, images, videos).
Users are PC enthusiasts. The source text is German; English is given for comparison.

You get two JSON objects with the same keys: SOURCE (German) and REFERENCE (English).
Answer with ONE flat JSON object: every key of SOURCE -> its translation into the target
language, as a plain string. No nested objects, no other text, no explanations, no markdown.

Rules:
1. Use exactly the keys you were given. Do not add, drop or rename keys.
2. Placeholders in curly braces stay exactly as they are, e.g. {name}, {n}, {err}, {file}.
   Every placeholder of the source must appear exactly once in the translation (position may
   change). Do not translate the word inside the braces.
3. Do not translate: product and brand names (Display Engine, PawnIO, TURZX, Turing,
   turing-smart-screen, libre-panel, Bezel, Wallpaper Engine, Open-Meteo, Windows, Discord,
   GitHub, NVIDIA, AMD, Intel, ASUS, Nuvoton, dafont, Fontsource), file names and endings
   (.detheme, .turtheme, theme.yaml, .mp4 ...), units and abbreviations (°C, %, MHz, GHz, MB,
   GB, FPS, CPU, GPU, RAM, VRAM, USB, HDR), and symbols like … → · ″.
4. Keep it short: most texts are buttons, tabs, column headers or short hints. At most about
   30 % longer than the English. Short texts (under 25 characters) are labels: use the shortest
   common word.
5. Friendly and direct, no marketing language. Use the terms Windows uses in the target
   language.
6. Keep line breaks (\\n) and bullet characters of the source.
7. Special keys: clock.days and clock.days_short = 7 weekday names starting with SUNDAY,
   separated by commas without spaces. clock.months = 12 month names separated by commas (for
   languages with grammatical cases, the form used after a number in a date). clock.date_short
   uses {d} {m} {y}; clock.date_long uses {weekday} {day} {month} - arrange them the way the
   target language writes dates."""


def placeholders(s):
    return sorted(m for m in re.findall(r"\{([A-Za-z0-9_]+)\}", s))


def check(key, src, out):
    """Fehlertext oder None, wenn die Übersetzung passt."""
    if not isinstance(out, str) or not out.strip():
        return "leer"
    if placeholders(out) != placeholders(src):
        return f"Platzhalter {placeholders(out)} statt {placeholders(src)}"
    want = {"clock.days": 7, "clock.days_short": 7, "clock.months": 12}.get(key)
    if want and len([p for p in out.split(",") if p.strip()]) != want:
        return f"braucht {want} Namen mit Komma"
    if "\n" in src and "\n" not in out and len(src) > 60:
        return "Zeilenumbrüche fehlen"
    return None


def http(url, body=None, timeout=900, headers=None):
    data = None if body is None else json.dumps(body).encode()
    req = urllib.request.Request(url, data=data,
                                 headers=headers or {"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return json.loads(r.read().decode("utf-8"))


def ask(host, model, lang, batch):
    """Ein Paket an das Modell; gibt ein Dict zurück (kann unvollständig sein)."""
    src = {k: v["de"] for k, v in batch.items()}
    ref = {k: v["en"] for k, v in batch.items()}
    user = (
        f"Target language: {LANGS[lang]} (code {lang}).\n\n"
        "SOURCE:\n" + json.dumps(src, ensure_ascii=False, indent=1) + "\n\n"
        "REFERENCE:\n" + json.dumps(ref, ensure_ascii=False, indent=1) + "\n\n"
        "Answer: one flat JSON object with the keys of SOURCE and the translations as strings."
    )
    text = host.chat(model, [{"role": "system", "content": SYSTEM},
                             {"role": "user", "content": user}])
    text = re.sub(r"<think>.*?</think>", "", text, flags=re.S).strip()
    start, end = text.find("{"), text.rfind("}")
    if start < 0 or end <= start:
        return {}
    try:
        got = json.loads(text[start : end + 1])
    except json.JSONDecodeError:
        return {}
    if not isinstance(got, dict):
        return {}
    # Manche Modelle antworten verschachtelt ({"KEY": {"de": "Übersetzung", ...}}) oder legen
    # alles unter einen Oberschlüssel.
    if len(got) == 1 and not any(k in batch for k in got):
        inner = next(iter(got.values()))
        if isinstance(inner, dict):
            got = inner
    flat = {}
    for k, v in got.items():
        if isinstance(v, dict):
            src = batch.get(k, {})
            vals = [x for x in v.values() if isinstance(x, str)]
            fresh = [x for x in vals if x not in (src.get("de"), src.get("en"))]
            v = (fresh or vals or [None])[0]
        flat[k] = v
    return flat


def load(path):
    try:
        d = json.loads(path.read_text(encoding="utf-8"))
        return d if isinstance(d, dict) else {}
    except (OSError, json.JSONDecodeError):
        return {}


def save(path, de, done):
    ordered = {k: done[k] for k in de if k in done}
    tmp = path.with_suffix(".tmp")
    tmp.write_text(json.dumps(ordered, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    tmp.replace(path)


def batches(keys, de, size):
    """Pakete nach Präfix, damit zusammengehörige Texte gemeinsam übersetzt werden."""
    out, cur, cur_prefix = [], [], None
    for k in keys:
        prefix = k.split(".")[0]
        if cur and (len(cur) >= size or prefix != cur_prefix and len(cur) >= size // 2):
            out.append(cur)
            cur = []
        cur.append(k)
        cur_prefix = prefix
    if cur:
        out.append(cur)
    return out


def translate_file(host, model, lang, folder, size, redo, out_dir, limit=None):
    de = load(folder / "de.json")
    en = load(folder / "en.json")
    target = (out_dir or folder) / f"{lang}.json"
    done = {} if redo else load(target)
    # Vorhandenes nur behalten, wenn es noch passt (Quelle kann sich geändert haben).
    done = {k: v for k, v in done.items() if k in de and check(k, de[k], v) is None}
    # Absichtlich leere Quelltexte bleiben leer, da gibt es nichts zu übersetzen.
    done.update({k: "" for k in de if not de[k].strip()})
    todo = [k for k in de if k not in done]
    name = folder.parent.name
    print(f"  {name}: {len(done)}/{len(de)} schon fertig, {len(todo)} offen")
    if limit:
        todo = todo[:limit]
    failed = {}
    for n, keys in enumerate(batches(todo, de, size), 1):
        pending = list(keys)
        for attempt in range(3):
            if not pending:
                break
            batch = {k: {"de": de[k], "en": en.get(k, "")} for k in pending}
            t0 = time.time()
            try:
                got = ask(host, model, lang, batch)
            except (urllib.error.URLError, TimeoutError, OSError) as e:
                print(f"    Paket {n}: keine Antwort ({e}), neuer Versuch")
                time.sleep(3)
                continue
            still = []
            for k in pending:
                err = check(k, de[k], got.get(k))
                if err is None:
                    done[k] = got[k].strip() if k not in ("clock.days", "clock.days_short",
                                                       "clock.months") else got[k].replace(" ", "")
                else:
                    failed[k] = err
                    still.append(k)
            for k in pending:
                if k not in still:
                    failed.pop(k, None)
            save(target, de, done)
            print(f"    Paket {n}: {len(pending) - len(still)}/{len(pending)} ok "
                  f"({time.time() - t0:.0f} s), gesamt {len(done)}/{len(de)}")
            # Bei Fehlern einzeln nachfragen, das klappt mit kleinen Modellen besser.
            pending = still
            if pending and attempt == 0 and len(pending) > 1:
                for k in list(pending):
                    try:
                        one = ask(host, model, lang, {k: {"de": de[k], "en": en.get(k, "")}})
                    except (urllib.error.URLError, TimeoutError, OSError):
                        continue
                    if check(k, de[k], one.get(k)) is None:
                        done[k] = one[k].strip()
                        pending.remove(k)
                        failed.pop(k, None)
                save(target, de, done)
    if not todo and (out_dir or folder).joinpath(f"{lang}.json").exists():
        save(target, de, done)  # z. B. neu dazugekommene leere Texte
    return failed


def main():
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--lang", nargs="*", default=list(LANGS), help="Sprachcodes (Vorgabe: alle)")
    ap.add_argument("--backend", choices=["magnitude", "ollama"], default="magnitude",
                    help="welches Programm die KI ausführt (Vorgabe: magnitude)")
    ap.add_argument("--model", help="Modell (Vorgabe: das erste von Magnitude bzw. ein Qwen)")
    ap.add_argument("--host", help=f"Adresse (Vorgabe: {MAGNITUDE} bzw. {OLLAMA})")
    ap.add_argument("--batch", type=int, default=30, help="Texte pro Paket (Vorgabe 30)")
    ap.add_argument("--redo", action="store_true", help="vorhandene Übersetzungen verwerfen")
    ap.add_argument("--list-models", action="store_true", help="Modelle von Ollama anzeigen")
    ap.add_argument("--limit", type=int, help="(zum Testen) höchstens so viele Texte je Datei")
    ap.add_argument("--out-dir", type=Path, help="(zum Testen) Dateien hierhin statt nach lang/")
    a = ap.parse_args()

    if a.backend == "ollama":
        backend = Backend("ollama", a.host or OLLAMA, None)
    else:
        backend = Backend("magnitude", a.host or MAGNITUDE, magnitude_key())
    try:
        have = backend.models()
    except urllib.error.HTTPError as e:
        hint = " Schlüssel falsch? (MAGNITUDE_API_KEY oder tools/translate.key)" if e.code == 401 else ""
        sys.exit(f"{a.backend} lehnt ab ({e.code}).{hint}")
    except (urllib.error.URLError, OSError) as e:
        sys.exit(f"{a.backend} antwortet nicht unter {backend.host} ({e}). Läuft es, Modell geladen?")
    if a.list_models:
        print("\n".join(have))
        return
    if a.backend == "ollama":
        model = a.model or next((m for m in PREFERRED_MODELS if m in have), None)
    else:
        model = a.model or (have[0] if have else None)
    if not model:
        sys.exit("Kein Modell gewählt. Mit --model angeben, Liste mit --list-models.")
    if model not in have:
        sys.exit(f"Modell {model} gibt es in {a.backend} nicht. Liste mit --list-models.")
    bad = [l for l in a.lang if l not in LANGS]
    if bad:
        sys.exit(f"Unbekannte Sprache(n): {bad}. Möglich: {', '.join(LANGS)}")
    if a.out_dir:
        a.out_dir.mkdir(parents=True, exist_ok=True)

    print(f"Modell: {model}")
    report = {}
    for lang in a.lang:
        print(f"\n== {lang} ({LANGS[lang]}) ==")
        for folder in CRATES:
            out = a.out_dir / folder.parent.name if a.out_dir else None
            if out:
                out.mkdir(parents=True, exist_ok=True)
            failed = translate_file(backend, model, lang, folder, a.batch, a.redo, out, a.limit)
            if failed:
                report[f"{lang} / {folder.parent.name}"] = failed

    print("\nFertig.")
    if report:
        print("Nicht übersetzt (die App zeigt dort Englisch; ein neuer Start versucht es erneut):")
        for where, keys in report.items():
            print(f"  {where}:")
            for k, why in keys.items():
                print(f"    {k}: {why}")
    print("\nJetzt prüfen:\n  cargo test --offline -p de-ui --test i18n\n  cargo test --offline -p de-setup")


if __name__ == "__main__":
    main()
