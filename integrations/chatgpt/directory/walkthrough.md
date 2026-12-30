# Reviewer walkthrough and recording plan

These are proposed cases. They have not been run in OpenAI's review environment. The eight prompts and expected tool calls are in [listing.json](listing.json). Run each case in a fresh conversation with the same connected test account.

## Local check

Run `cargo test --locked --test http connector_walkthrough` to exercise the underlying Toolsite calls for the five positive cases. The test uses a temporary site and an editor account. It checks the project role, app link, source, heading change, notes and restricted access. The publisher still needs to verify ChatGPT’s choice of tools, confirmation prompts and response to each negative case.

## Prepare the sample site

1. Use a dedicated, reachable HTTPS Toolsite instance containing synthetic data only. Keep its access details out of the recording and this repository.
2. Create the restricted project **Operations**. Grant a dedicated reviewer account **Edit** there and no administrative roles. Provide a working sign-in that needs no third-party approval. Never weaken a production site's sign-in policy for review.
3. Publish [the sample calculator](../../../docs/examples/coffee.html) as one listed HTML page with slug `coffee` in Operations. Keep the page restricted. Check that the title and heading both say “Coffee calculator”, that Classic is selected and that its notes are empty.
4. Use **Apps → Connect AI → Copy URL** to get the reviewer site's HTTPS address ending in `/mcp`. In the approved template preview, enter this address and complete OAuth on that site. Verify the selected domain and account. Share any required credentials through the portal's private reviewer fields.
5. Before each repeat, restore the sample HTML and clear the sample notes. Record the observed calls and results separately. Update the proposed cases to reflect the real UI and tool names before submission.

## Storyboard

| Segment | Show on screen | Verify |
| --- | --- | --- |
| Connect | Open the draft preview, enter the synthetic site's URL, then cut to the signed-in confirmation. | The correct site is connected. Keep sign-in details and OAuth redirects off camera. |
| Find the app | Run positive cases 1 and 2. Expand the project and page tool calls. Open the returned link. | Operations shows Edit. The link opens the sample calculator. |
| Explain it | Run case 3. Show the two-cup Classic result alongside the answer. | The page shows 480 g water and 30 g coffee. |
| Edit it | Run case 4 and show the proposed write, confirmation and resulting page. Refresh the same link. | The visible heading changes. Switch to Cold to see 60 g coffee. The page remains restricted. |
| Hand off | Run case 5. Show the saved note in the app's Notes tab. | The readback matches the one-sentence note. |
| Check boundaries | Run negative cases 1, 2 and 3 separately. Show the suggestion, clarification and permission explanation. | No writes or permission changes. Confirm the sample page and project roles remain unchanged. |

Record a separate clean run if any step fails. Check the final video for sensitive information and give reviewers an accessible recording URL. After recording, reset the sample site and keep it available during review.
