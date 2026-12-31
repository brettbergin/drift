// No real SDK, token, profile or external connection.
import { strict as assert } from "node:assert";
import { spawnSync } from "node:child_process";
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const home = mkdtempSync(join(tmpdir(), "drift-test-"));
try {
    const sdk = join(home, ".local/share/drift/copilot/node_modules/@github/copilot-sdk");
    mkdirSync(join(sdk, "dist"), { recursive: true });
    writeFileSync(join(sdk, "package.json"), JSON.stringify({ version: "1.0.34", type: "module" }));
    writeFileSync(join(sdk, "dist/index.js"), `
        export class CopilotClient {
            async start() {
                if (process.env.TEST === "runtime") throw new Error("Could not resolve @github/copilot-sdk-darwin-arm64. secret");
                if (process.env.TEST === "network") throw new Error("ECONNREFUSED secret");
            }
            async stop() {}
            async getAuthStatus() { return { isAuthenticated: process.env.TEST !== "missing", authType: "user" }; }
            async listModels() { return [{ id: "fixture" }, { id:"blocked", policy:{state:"disabled"} }]; }
            async createSession(config) {
                if (config.enableConfigDiscovery || config.availableTools.length ||
                    config.excludedTools.length !== 3 || (await config.onPermissionRequest()).kind !== "reject")
                    throw new Error("tools enabled");
                const events = {};
                return {
                    on(name, callback) { events[name] = callback; },
                    async sendAndWait(request, timeout) {
                        if (timeout !== 30 * 60 * 1000) throw new Error("unexpected stream deadline");
                        if (process.env.TEST === "expired") throw new Error("401 secret");
                        if (process.env.TEST === "rate") throw new Error("429 secret");
                        events["assistant.message_delta"]({data:{deltaContent:"response"}});
                        if (process.env.TEST === "cut") return undefined;
                        events["assistant.usage"]({data:{inputTokens:8,outputTokens:3}});
                        return { data: { content: "response" } };
                    }
                };
            }
        }
    `);
    for (const [name, expected] of [
        ["runtime", [{failure:"sdk_load"}]], ["network", [{failure:"offline"}]],
        ["models", [{models:["fixture"]}]],
        ["missing", [{failure:"auth"}]], ["expired", [{failure:"auth"}]],
        ["rate", [{failure:"rate"}]], ["cut", [{text:"response"},{failure:"interrupted"}]],
        ["ok", [{text:"response"},{usage:{input:8,output:3}},{done:true}]]
    ]) {
        const reply = spawnSync(process.execPath, [fileURLToPath(new URL("../src/copilot.mjs", import.meta.url))], {
            encoding: "utf8", cwd: home, env: { HOME: home, TEST: name },
            input: JSON.stringify(name === "models" ? {list_models:true} : { model:"fixture", prompt:"synthetic" }), timeout: 5000
        });
        assert.equal(reply.status, 0, reply.stderr);
        assert.deepEqual(reply.stdout.trim().split("\n").map(line => JSON.parse(line)), expected);
        assert.equal(reply.stderr, "");
    }
} finally {
    rmSync(home, { recursive: true, force: true });
}
