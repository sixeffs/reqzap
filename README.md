# The project's bot

This branch holds no app code. It lets the project's bot make commits that GitHub signs, so they show as Verified.

1. Push the finished version as one commit on top of `master`, to a branch called `draft/VERSION`. That starts no build.
2. On this branch, put this in `request.json` and push it:

       { "from": "draft/1.2.3", "onto": "master", "to": "release/1.2.3" }

The bot makes a new commit with the same files and message, points `release/VERSION` at it and deletes the
draft branch. The normal build then starts. Move `master` with a fast-forward, because a squash or rebase
would replace the signed commit.

The first commit of the repository is made the same way, without `onto` and with `"to": "master"`. That works only
while `master` doesn't exist.

The bot can only read and write code in this repository. It isn't allowed to change workflow files, although GitHub
let it commit one that was already on the draft branch. It has no way around the rules for `master` and `v*` tags.
