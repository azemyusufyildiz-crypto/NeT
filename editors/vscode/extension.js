// `net lsp` dil sunucusunu başlatır; dosyayı çalıştırma komutunu ekler.
const vscode = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

let client;
const net = () => vscode.workspace.getConfiguration("net").get("path") || "net";

async function start() {
  client = new LanguageClient("net", "NeT", { command: net(), args: ["lsp"] }, { documentSelector: [{ scheme: "file", language: "net" }] });
  try {
    await client.start();
  } catch (e) {
    client = undefined;
    const pick = await vscode.window.showErrorMessage(`'${net()} lsp' could not be started. Install NeT or set "net.path". (${e.message ?? e})`, "Settings");
    if (pick) vscode.commands.executeCommand("workbench.action.openSettings", "net.path");
  }
}

async function run() {
  const doc = vscode.window.activeTextEditor?.document;
  if (doc?.languageId !== "net" || !(await doc.save())) return;
  const folder = vscode.workspace.getWorkspaceFolder(doc.uri);
  // Kabuk kullanılmaz: yoldaki boşluk ve özel karakterler sorun çıkarmaz.
  const task = new vscode.Task({ type: "process" }, folder ?? vscode.TaskScope.Workspace, "run", "NeT", new vscode.ProcessExecution(net(), ["run", doc.fileName]));
  task.presentationOptions = { clear: true };
  await vscode.tasks.executeTask(task);
}

exports.activate = async context => {
  context.subscriptions.push(
    vscode.commands.registerCommand("net.run", run),
    vscode.commands.registerCommand("net.restart", async () => { await client?.stop(); await start(); }),
  );
  await start();
};
exports.deactivate = () => client?.stop();
