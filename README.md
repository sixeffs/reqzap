# Trying the finished app

This branch holds no app code. Its workflow installs the finished installers of a version, then uses the app through
its own window: it installs every module and sends made-up requests to public test services.

macOS has no way to steer the app's window, so there the app is only started.

Modules can be newer than the app. For those, another workflow installs the released app with its own modules, updates
them in the window and tries what is new, against servers that run on the same machine.

| Change this on `live-test` | To try |
| --- | --- |
| `app-version.txt` | the app built on `release/VERSION` |
| `modules-version.txt` | the modules built on `release/modules-VERSION` |
