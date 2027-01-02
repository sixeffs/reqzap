# Contributing

Thank you for helping. Small, focused changes are the easiest to review.

1. For anything bigger than a fix, open an issue first, so nobody does work that can't be used.
2. Follow "Run it" in the [README](README.md) to build the app, and run `cargo test -p reqzap-core`.
3. Add your change under "Unreleased" in [CHANGELOG.md](CHANGELOG.md), or for a module in
   [modules/CHANGELOG.md](modules/CHANGELOG.md).
4. Open a pull request. It is merged only when it passes on Windows, macOS and Linux.

## What you may contribute

- Only send work that you wrote yourself, or that has a license allowing it here. Say where it comes from.
- If an employer or client may own what you write, get their permission first.
- Don't send code, documents or logos from other products, and never include real passwords, tokens or
  personal data, also not in tests or screenshots.
- New dependencies need a license that `npm run licenses` accepts.

By contributing, you agree that your work is licensed under the [Apache License 2.0](LICENSE), as
section 5 of that license describes, and that you have the right to offer it.
