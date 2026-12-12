# LeanHop adapters

The [agent reader](../src/adapters.rs) processes one invocation per stream. The [Git, GitHub and Jira adapters](../src/integrations.rs) supply other facts. The [quick start](../docs/QUICKSTART.md) lists accepted fields and supported commands.

For another client, submit [normalized events](../contracts/EVENT_MODEL.md) using the Rust library or JSON Lines. Preserve source, stream and sequence on replay. Distinguish tool requests from results and requested model from reported model. Declare known usage semantics and record gaps.

Each adapter should have fixtures for success, duplication, interruption, missing fields, redaction and unknown versions. The [research notes](../docs/RESEARCH.md) describe potential integration signals.
