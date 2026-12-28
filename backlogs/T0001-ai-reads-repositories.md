# T0001 — The AI reads the code of a project's repositories

Projects list their repositories with a name, a URL and a description ([B10](../rules/B10-projects.md)). The AI gets only names
and descriptions.

Idea: index the code or docs of the repositories, so that the AI asks better questions and gives better tips.

Open questions:

- Which credentials, kept where, and with which read scope?
- Which parts may go to a hosted AI provider?
- Clone and index, or ask the host's API per question? How is it kept up to date?
