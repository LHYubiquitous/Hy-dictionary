# Header probe

Requires Python 3.11+ and no third-party packages. From this directory:

```sh
python -m unittest -v test_mdict_header.py
python mdict_header.py path/to/dictionary.mdx path/to/dictionary.mdd
```

The probe checks bounded UTF-16LE XML header parsing and Adler-32 integrity and prints a small metadata summary. It does **not** decode keys, records, redirects, styles or MDD resources. Do not commit sample dictionaries or copied entry text.

For the optional local streaming experiment, install `mdtta==2.0.2` in a project-local ignored `.venv`, then run `python probes/local_mdtta_probe.py <local-sample-dir>` from the repository root. The directory must contain one paired MDX/MDD stem. The script prints only counts, timings, byte lengths and short SHA-256 prefixes. It does not implement indexed lookup or safe rendering. Never run it against a sample you are not authorized to inspect, and never commit its input or extracted content.
