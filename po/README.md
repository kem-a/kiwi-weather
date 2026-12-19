# Translating Kiwi Weather

## Dependencies

Install the required tools before working with translations:

```bash
# Debian / Ubuntu
sudo apt install gettext python3

# Fedora
sudo dnf install gettext python3
```

## Workflow

The helper script at `scripts/translations.sh` regenerates the template,
merges it into the `.po` files and validates the result.

### 1. Regenerate the template only

```bash
./scripts/translations.sh --pot-only
```

This updates `po/kiwi-weather.pot` and leaves all `.po` files untouched.

### 2. Update all translations

```bash
./scripts/translations.sh
```

This extracts strings, creates missing `.po` files from `po/LINGUAS`, merges
the template into each one and validates every file with `msgfmt`.

### 3. Export untranslated strings

```bash
./scripts/translations.sh --export lv      # -> po/lv.yaml
```

Only untranslated strings are exported. Fuzzy entries are skipped, so fix
those directly in the `.po` file. The one plural entry (`%s day` / `%s days`)
is skipped too: fill its `msgstr[N]` lines in the `.po` file.

### 4. Translate

Open the generated YAML file and fill in the `msgstr` fields:

```yaml
entries:
  - msgid: "Next Full Moon"
    msgstr: "Nākamais pilnmēness"
    locations: "src/detail.rs:441"
```

Keep the placeholders (`%s`, `%%`) as they appear in `msgid`. Number them
(`%2$s … %1$s`) to change their order. In entries such as `weekday|Sun`, the
part before `|` is context: translate only the rest and leave the context out.
Don't use `"`, `&` or `<` in a translation.

### 5. Import translations

```bash
./scripts/translations.sh --import lv      # reads po/lv.yaml -> po/lv.po
```

The script validates the `.po` file before and after importing.

### 6. Submit

Commit the updated `.po` file and open a pull request.

Useful flags:

- `--check-only` validates every `.po` file without changing anything.
- `--fix` marks broken entries as fuzzy so they can be repaired by hand.
- `--help` prints the full usage text.

## Adding a language

1. Add the language code to `po/LINGUAS` (for example `fr`).
2. Run `./scripts/translations.sh` to create `po/<code>.po` from the template.
3. Use `--export` and `--import` as described above.

## Translation sources

`po/POTFILES` lists the Rust sources scanned for translatable strings. They
use `gettext()`, `gettext_q()` (context), `i18n_f()` (placeholders) and
`ngettext()` (plurals) from `src/i18n.rs`.

## Desktop entry

`data/com.github.KiwiWeather.desktop` is not in `po/POTFILES`. Its `Comment`
and `Keywords` are translated inline, one `Key[code]=` line per language in
`po/LINGUAS`. Add those lines when adding a language.

## Translation Status

Counted with `./scripts/translations.sh --check-only` on 2026-12-19, out of 362 strings.

| Language | Code | Translated | Fuzzy |
| -------- | ---- | ---------- | ----- |
| Arabic | ar | 100.0% (362) | 0 |
| German | de | 100.0% (362) | 0 |
| Greek | el | 100.0% (362) | 0 |
| Spanish | es | 100.0% (362) | 0 |
| Estonian | et | 100.0% (362) | 0 |
| Finnish | fi | 100.0% (362) | 0 |
| French | fr | 100.0% (362) | 0 |
| Irish | ga | 100.0% (362) | 0 |
| Italian | it | 100.0% (362) | 0 |
| Japanese | ja | 100.0% (362) | 0 |
| Kazakh | kk | 100.0% (362) | 0 |
| Korean | ko | 100.0% (362) | 0 |
| Lithuanian | lt | 100.0% (362) | 0 |
| Latvian | lv | 100.0% (362) | 0 |
| Norwegian Bokmål | nb | 100.0% (362) | 0 |
| Dutch | nl | 100.0% (362) | 0 |
| Polish | pl | 100.0% (362) | 0 |
| Portuguese (Brazil) | pt_BR | 100.0% (362) | 0 |
| Swedish | sv | 100.0% (362) | 0 |
| Ukrainian | uk | 100.0% (362) | 0 |
| Vietnamese | vi | 100.0% (362) | 0 |
| Chinese (Simplified) | zh_CN | 100.0% (362) | 0 |

## Note

> Some translations are machine-generated and may contain mistakes. Native speakers are welcome to review and improve them!

## Testing translations locally

```bash
LANGUAGE=de cargo run
```

`build.rs` compiles the `.po` files, and a `cargo run` build finds them, so
this needs no install. The AppImage scripts bundle the `.mo` files for the
languages in `po/LINGUAS`.

## Further Reading

- [GNU gettext Manual](https://www.gnu.org/software/gettext/manual/gettext.html)
- [xgettext invocation](https://www.gnu.org/software/gettext/manual/html_node/xgettext-Invocation.html)
