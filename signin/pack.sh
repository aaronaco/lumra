#!/bin/bash
# Builds everything and puts what belongs together into target/pack. `signin.exe install` in there does the rest.
cd "$(dirname "$0")" && cargo build --release || exit 1
rm -rf target/pack && mkdir target/pack
cp target/release/{signin.exe,lumra_signin.dll} ../assets/{Inter.ttf,Inter-LICENSE.txt} target/pack/
ls -l target/pack
