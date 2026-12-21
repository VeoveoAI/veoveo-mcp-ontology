# Serve a repository as an MCP

Copy this directory, including the dotfiles, to the root of a new Lore
repository. Preserve the executable bit on `openshell/run`. Replace
`workshop` there with your own MCP slug. Use the same slug for every branch
of this provider.

Keep only the content you publish. This example has an OKF definition in
`knowledge/` and an Agent Skill in `skills/inspect-delivery/`. Add a
`scenarios/` directory containing your own Rhai entry points to offer a
Simulation project. Include the assets they reference. The content server
never executes the scenario.

Push the intended branch through the normal Factory workflow. In Hub, select
the provider's deployment and verify its serving revision. Check that the
domain listing and skill manifest refer to that revision. If you included
scenarios, open Projects to inspect the same revision. A reader needs a
native repository grant. Changing a repository tag has no effect.

To review the registration without connecting to Hub, run this from the
checkout with the Factory toolchain and an isolated key directory.

```sh
VEOVEO_KEY_DIRECTORY="$PWD/target/preview-keys" openshell/run \
    --describe-registration \
    --deployment-id 019a5b30-0000-7000-8000-000000000001 \
    --public-base-url https://workshop.example
```

For this example the registration declares `workshop://content/knowledge`,
`workshop://content/skills` and the SDK's scoped skill template. It exposes
no review tools. Update the pinned Git revision in `openshell/run` to change
the runtime.
