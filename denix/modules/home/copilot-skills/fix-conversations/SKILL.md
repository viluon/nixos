---
name: fix-conversations
description: >
  Reply "fixed" on each review conversation of the PR for the current branch,
  link it to the force-push that fixed the conversation, and resolve the conversation.
  Use when the user types /fix-conversations.
---

## 1. Get the data

1. Run `gh pr view --json number,url`. Get `HOST`, `OWNER`, `REPO` and `NUMBER` from the URL.
   For GitHub Enterprise Server, set `GH_HOST=<host>` for each `gh` command.
2. Get your login with `gh api user --jq .login`.
3. Send one GraphQL query for the PR:
   - `timelineItems(itemTypes:[HEAD_REF_FORCE_PUSHED_EVENT], last:100) { nodes { ... on HeadRefForcePushedEvent { createdAt actor{login} beforeCommit{oid} afterCommit{oid} } } }`
   - `reviewThreads(first:100) { nodes { id isResolved path line originalLine comments(first:20) { nodes { author{login} createdAt body diffHunk originalCommit{oid} } } } }`
4. Select the conversations that another user started and that have no compare-link reply from you.
   If the user gave a reviewer name, select only the conversations of that reviewer.
5. For each conversation, examine your force-pushes after its first comment.
   If a commit is not available, run `git fetch origin <oid>`.

## 2. Find the force-push that fixed each conversation

1. The comment is about the last line of `diffHunk` at `originalCommit`. Find what the reviewer asked for.
   The session history (`session_store_sql`) can show how you fixed it.
2. Select a pattern of the old code that the fix removes, and a pattern of the new code that the fix adds.
   Count both in each force-push tree with `git grep -c`.
3. The fix is in the first force-push where the old pattern is gone and the new pattern is present.
   Ignore rebases: their diffs have only changes from the base branch.
   Read the diff of that force-push to make sure that it contains the fix.
4. If the fix is in more than one force-push, use the last one.
   If no code change fixed a conversation, do not reply to it.
   Tell the user about these cases.

## 3. Get approval from the user

Show a Markdown table with the start of the comment, the file path, the force-push (short hashes and time) and the evidence.
Then get approval with `ask_user`, in plain text without Markdown. Do not post before the user approves.

## 4. Reply to and resolve each conversation, one at a time

Do not work in parallel: parallel replies can stay PENDING in a review that GitHub already submitted.

```sh
gh api graphql \
  -f query='mutation($t:ID!,$b:String!){addPullRequestReviewThreadReply(input:{pullRequestReviewThreadId:$t,body:$b}){comment{databaseId state url}}}' \
  -f t="$THREAD_ID" -f b="[fixed](https://$HOST/$OWNER/$REPO/compare/$BEFORE..$AFTER)"
gh api graphql \
  -f query='mutation($t:ID!){resolveReviewThread(input:{threadId:$t}){thread{isResolved}}}' \
  -f t="$THREAD_ID"
```

Use the full 40-character hashes. Do not post other text.
Resolve the conversation only when the reply is `SUBMITTED`.
If the reply is `PENDING`, submit your pending review (`reviews(states:[PENDING])`, then `submitPullRequestReview(event:COMMENT)`).
If the submit fails because GitHub already submitted the review, delete the reply with `deletePullRequestReviewComment` and post it again.

## 5. Do a check of the result

Query the conversations again. Make sure that each conversation is resolved, each reply is `SUBMITTED`, and each link has the correct force-push.
Show the user a table with these three values for each conversation.
