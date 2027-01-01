export const keyOf = (name: string) => name.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
export function fileTitle(path: string) {
  return (path.replace(/\\/g,"/").split("/").pop() ?? "").replace(/\.(exe|sh|appimage|x86_64)$/i, "")
    .replace(/[-_. ](?:win(?:32|64)|x64|shipping|dx1[12])(?:[-_. ]shipping)?$/i, "")
    .replace(/[._]+/g, " ").trim();
}
export const installerFile = (path: string) => /\.msi$/i.test(path) || /^(setup|install(?:er)?)(\b|_)/i.test(fileTitle(path));
export function guesses(path: string) {
  const file = fileTitle(path);
  const parent = path.split("/").slice(0,-1).reverse().find(part => part && !/^(bin(aries)?|win(32|64)|x(86|64)|retail|release|shipping|games?|downloads?|common|pc|program files( \(x86\))?)$/i.test(part));
  const folder = parent?.replace(/[._]+/g, " ").replace(/\s*[(\[].*$/, "").replace(/[- ]+(repack|v\d+).*$/i, "").trim();
  return [...new Set([folder, file].filter((s): s is string => !!s && !/^(game|start|launcher|setup|play|install|shipping)$/i.test(s)))];
}
export function matchesGame(path: string, title: string) {
  const file = keyOf(fileTitle(path)), game = keyOf(title);
  return !!file && !!game && (file === game || file === "play"+game);
}
export function backPath(path: string, roots: string[], up?: string | null) {
  if (roots.includes(path) || path === "/" || up === null) return undefined;
  return up || path.slice(0, path.lastIndexOf("/")) || "/";
}

export function blockedFile(path: string, title: string) {
  const base = fileTitle(path);
  if (/^(unitycrashhandler(32|64)?|ue(prereq|4prereq).*|vc[ ._-]?redist.*|dotnet[ ._-]?runtime.*|crashpad[ ._-]?handler|dxwebsetup|unins[0-9]+)$/i.test(base))return "Đây là công cụ phụ. Chọn file chạy game.";
  if (/^(unins\d*|uninstall|crashreportclient|crashhandler|vcredist|vc redist|dxsetup)(\b|$)/i.test(base))
    return "Đây là file phụ. Hãy chọn file chạy game.";
  if (keyOf(title) === "dispatch" && keyOf(base).includes("godofwar"))
    return "File này thuộc God of War. Hãy chọn lại file của Dispatch.";
  return "";
}
