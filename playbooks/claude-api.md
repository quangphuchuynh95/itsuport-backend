# Try the real Claude API

The app answers with canned text (`ai.driver = "fake"`) until you switch it. No test ever calls the real API.

1. Install Anthropic's CLI if it is missing: `curl -fsSL https://platform.claude.com/install/ant.sh | sh`. `ant auth login`
   signs you in to the Claude Console. The backend itself needs an API key: create one in the Console, in the
   organization that holds your credits.
2. Put it in `.env`, which is git-ignored. Never put it in `config.toml`, a commit or a chat:

   ```sh
   ITSUPORT_AI__DRIVER=anthropic
   ITSUPORT_AI__API_KEY=...
   ```

3. Run `./no-parallel cargo run -- config check`. It validates the settings but does not call the API.
4. Start the app and send one message in a report. Then check the usage page of the Console.

To see the provider's own reason for an error, start the app with
`ITSUPORT_LOG__LEVEL=info,itsuport_integrations=debug`. The reason can quote a report, so do not leave this on in
production.

| Symptom | Cause |
|---|---|
| "The AI is not available" and the log says `Refused(Authentication)` | wrong or revoked key |
| `Refused(BadRequest)` right after a working period | often no credit left; look at the Console's billing page |
| `RateLimited` or `Unavailable(Overloaded)` | retry later; the employee can press "Try again" |
| "The AI declined" | the safety filter; `ai.refusal_fallback` lets another model try |

Every message costs two calls. `ai.effort`, `ai.max_history_messages` and `ai.max_images` change the cost most.
Screenshots and logs leave the company unless `ai.send_attachments = false`. Text is
[masked](../rules/B07-ai-and-knowledge.md#3-privacy-and-failure) first, screenshots are not.
