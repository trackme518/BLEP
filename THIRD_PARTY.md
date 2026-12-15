# Third-party notices

BLEP is distributed under the MIT license (see [LICENSE](LICENSE)). It builds
on the following third-party software, whose licenses are reproduced in
[third_party/](third_party/).

## btleplug

- Project: btleplug — <https://github.com/deviceplug/btleplug>
- Version used: 0.13.5 (Cargo dependency of `blep-core`)
- License: BSD 3-Clause — Copyright (c) 2020-2021, Nonpolynomial. All rights reserved.

btleplug is statically linked into the BLEP native library
(`libblep.dylib` / `libblep.so` / `blep.dll`), so every binary build of BLEP
contains btleplug code. Its BSD 3-Clause notice is reproduced in
[third_party/btleplug-LICENSE.md](third_party/btleplug-LICENSE.md) and is also
embedded in `BLEP.jar` under `blep/`.

Portions of btleplug were forked from other projects and carry their own
notices, included in the same file:

- Rumble — MIT / Apache-2.0, Copyright (c) 2014 The Rust Project Developers
- blurmac — BSD 3-Clause, Copyright (c) 2017 Akos Kiss

BSD 3-Clause and MIT are compatible: both are permissive, and BSD 3-Clause
only adds the non-endorsement clause. Redistributing BLEP in source or binary
form requires keeping the copyright notice, the list of conditions and the
disclaimer with the distribution, which is why these files ship with the
Processing library folder and inside the jar.
