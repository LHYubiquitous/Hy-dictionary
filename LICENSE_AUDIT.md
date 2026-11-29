# License and provenance ledger

No third-party source code or dictionary data has been imported. This ledger records upstream claims; verify exact versions, dependency trees and redistribution terms before inclusion. Project license remains undecided.

| Component | Upstream license claim | Intended mode | Gate |
| --- | --- | --- | --- |
| [mdictlib 0.2.8](https://github.com/lonelam/mdictlib) | MIT per crate manifest | Local Rust interoperability comparator | Cargo.lock pins dependencies; audit their licenses and implementation before shipped use |
| [rs-mdict](https://github.com/unico-serein/rs-mdict) | MIT | Alternative library | Same audit and sample tests |
| [mdict-parser](https://github.com/eatgrass/mdict-parser) | MIT | Research only | MDD support missing upstream |
| [mdict-rs](https://github.com/Initsnow/mdict-rs) | AGPL-3.0-only | Alternative under license review | Decide compatibility before any embedding |
| [js-mdict](https://github.com/terasum/js-mdict) | AGPL-3.0 on current upstream | Alternative under license review | Verify pinned version and obligations |
| [mdtta 2.0.2](https://pypi.org/project/mdtta/) | MIT on PyPI | Local Python interoperability comparator | Audit exact wheel and transitive dependencies before any shipped use; not selected for product |
| [GoldenDict-ng](https://github.com/xiaoyifang/goldendict-ng) | GPLv3+ | Architecture reference only | No code copying without deliberate project licensing |
| [ECDICT](https://github.com/skywind3000/ECDICT) | Repo advertises MIT | Potential data import | Audit dataset origin and individual file terms |
| [Argos Translate](https://github.com/argosopentech/argos-translate) | Library advertises MIT/CC0 | Translation research | Audit model packages independently |
| User supplied Oxford MDX/MDD and extras | Commercial, redistribution rights unverified | Local interoperability test only | Never commit, bundle, publish, quote entries or upload to CI |

Dictionary content, code, model weights and translations have separate rights. A locally imported file's usability does not imply permission to redistribute it. Keep all test fixtures original and freely licensed. Before public release, generate an SBOM and attribution notices from pinned dependencies and review all packaged assets.
