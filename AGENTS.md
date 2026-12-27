# Emerald on macOS

For every app build, run `sh scripts/bundle-macos.sh` and ensure the new build is installed at `/Applications/Emerald.app`. If the shell cannot write to Applications, copy the signed `dist/Emerald.app` there using Finder. Verify with `codesign --verify --strict /Applications/Emerald.app` and `diff -qr dist/Emerald.app /Applications/Emerald.app`. Launch the installed copy.
