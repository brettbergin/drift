// Launched from a fresh private directory. Resolve only the separately
// installed SDK in the user's application data, never the workspace.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
const emit = event => process.stdout.write(JSON.stringify(event) + "\n");
const base = join(process.env.HOME, ".local", "share", "drift", "copilot", "node_modules", "@github", "copilot-sdk");
let client;
let setupFailure = "sdk_missing";
try {
    const contents = readFileSync(join(base, "package.json"), "utf8");
    setupFailure = "sdk_load";
    if (JSON.parse(contents).version !== "1.0.34") {
        setupFailure = "sdk_version";
        throw new Error("unsupported sdk");
    }
    const { CopilotClient } = await import(pathToFileURL(join(base, "dist", "index.js")).href);
    const input = JSON.parse(readFileSync(0, "utf8"));
    client = new CopilotClient({ useLoggedInUser: true, logLevel: "error" });
    setupFailure = undefined;
    await client.start();
    const auth = await client.getAuthStatus();
    if (!auth.isAuthenticated || (auth.authType && auth.authType !== "user")) {
        emit({ failure: "auth" });
    } else if (input.check_auth === true) {
        emit({ signed_in: true });
    } else if (input.list_models === true) {
        const models = await client.listModels();
        emit({ models: models.filter(m => m.policy?.state !== "disabled").map(m => m.id) });
    } else if (!(await client.listModels()).some(model => model.id === input.model && model.policy?.state !== "disabled")) {
        emit({ failure: "model" });
    } else {
        const session = await client.createSession({
            model: input.model, streaming: true,
            configDirectory: process.cwd(), workingDirectory: process.cwd(),
            enableConfigDiscovery: false, availableTools: [],
            excludedTools: ["builtin:*", "mcp:*", "custom:*"],
            onPermissionRequest: async () => ({ kind: "reject" })
        });
        let received = false;
        session.on("assistant.message_delta", event => {
            if (event.data.deltaContent) {
                emit({ text: event.data.deltaContent });
                received = true;
            }
        });
        session.on("assistant.usage", event => {
            const { inputTokens, outputTokens } = event.data;
            if (Number.isInteger(inputTokens) && Number.isInteger(outputTokens)) {
                emit({ usage: { input: inputTokens, output: outputTokens } });
            }
        });
        const final = await session.sendAndWait({ prompt: input.prompt }, 30 * 60 * 1000);
        if (!received && final?.data?.content) emit({ text: final.data.content });
        emit(final ? { done: true } : { failure: "interrupted" });
    }
} catch (error) {
    const message = String(error?.message ?? "");
    const failure = /401|403|authenticat|sign in/i.test(message) ? "auth" :
        /429|rate limit|quota/i.test(message) ? "rate" :
        /ENOENT|@github\/copilot-sdk-|platform package/i.test(message) ? "sdk_load" :
        /network|connect|ECONN|ENOTFOUND|ETIMEDOUT|proxy|certificate/i.test(message) ? "offline" : "interrupted";
    emit({ failure: setupFailure ?? failure });
} finally {
    if (client) await client.stop().catch(() => {});
}
