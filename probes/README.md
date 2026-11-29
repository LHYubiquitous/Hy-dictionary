# Header probe

Requires Python 3.11+ and no third-party packages. From this directory:

```sh
python -m unittest -v test_mdict_header.py
python mdict_header.py path/to/dictionary.mdx path/to/dictionary.mdd
```

The probe checks bounded UTF-16LE XML header parsing and Adler-32 integrity and prints a small metadata summary. It does **not** decode keys, records, redirects, styles or MDD resources. Do not commit sample dictionaries or copied entry text.
