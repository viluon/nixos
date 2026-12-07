---
name: fix-conversations
description: >
  Reply "fixed" on each review conversation of current branch's PR, link force-push that fixed it, then resolve conversation.
---

## 1. Data

1. GitHub Enterprise Server: set `GH_HOST=<host>` per `gh` command
2. One GraphQL query on current branch's PR:
   - `timelineItems(itemTypes:[HEAD_REF_FORCE_PUSHED_EVENT],last:100){nodes{...on HeadRefForcePushedEvent{createdAt actor{login} beforeCommit{oid} afterCommit{oid}}}}`
   - `reviewThreads(first:100){nodes{id isResolved path comments(first:20){nodes{author{login} createdAt body diffHunk originalCommit{oid}}}}}`
3. Select conversations started by other users, without own compare-link reply. User named reviewer: only theirs
4. Per conversation, examine own force-pushes after first comment. Missing commit: `git fetch origin <oid>`

## 2. Find fixing force-push

1. Comment targets last line of `diffHunk` at `originalCommit`. Find reviewer's request. Session history (`session_store_sql`) may show how you fixed it
2. Pick pattern fix removes (old code) and pattern fix adds (new code). Count both per force-push tree: `git grep -c`
3. Fixing force-push: first where old pattern gone and new present. Ignore rebases (diff has only base-branch changes). Read its diff, confirm fix
4. Fix spread over several force-pushes: use last. No code change fixed conversation: skip it. Tell user both cases

## 3. Approval

Show Markdown table: comment start, file path, force-push (short hashes, time), evidence. Get approval via `ask_user`, plain text, no Markdown. Post nothing before approval

## 4. Reply and resolve, one conversation at a time

Never parallel: parallel replies can stay PENDING in review GitHub already submitted

```sh
gh api graphql \
  -f query='mutation($t:ID!,$b:String!){addPullRequestReviewThreadReply(input:{pullRequestReviewThreadId:$t,body:$b}){comment{id state url}}}' \
  -f t="$THREAD_ID" -f b="[fixed](https://$HOST/$OWNER/$REPO/compare/$BEFORE..$AFTER)"
gh api graphql \
  -f query='mutation($t:ID!){resolveReviewThread(input:{threadId:$t}){thread{isResolved}}}' \
  -f t="$THREAD_ID"
```

Full 40-char hashes. No other text. Resolve only after reply is `SUBMITTED`
Reply `PENDING`: submit own pending review (`reviews(states:[PENDING])`, then `submitPullRequestReview(event:COMMENT)`)
Submit fails because GitHub already submitted review: delete reply (`deletePullRequestReviewComment` with its `id`), post again

Finally re-query and show user per conversation: resolved, reply state, linked force-push
