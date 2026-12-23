const invoke = window.__TAURI__.core.invoke;
const $ = (id) => document.getElementById(id);
const NAMES = { nginx: "Nginx", mysql: "MySQL", postgres: "PostgreSQL" };
let busy = false;
let last = "";

// Crea elementos con textContent: los nombres de carpetas nunca se interpretan como HTML.
function el(tag, props = {}, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
}

async function run(command, args) {
  if (busy) return;
  busy = true;
  $("error").hidden = true;
  document.querySelectorAll("button, select").forEach((b) => (b.disabled = true));
  try {
    await invoke(command, args);
  } catch (e) {
    $("error").textContent = String(e);
    $("error").hidden = false;
  }
  busy = false;
  document.querySelectorAll("button, select").forEach((b) => (b.disabled = false));
  last = "";
  await refresh();
}

function serviceRow(key, s) {
  const on = s[key];
  const versions = s[key + "_versions"];
  const name = el("div", { className: "name" }, el("span", { className: on ? "dot on" : "dot" }), el("strong", { textContent: NAMES[key] }));
  let info = versions[0] || "no instalado";
  if (key === "nginx" && on) info += s.php ? " · con PHP" : " · PHP no arrancó";
  const button = el("button", {
    textContent: on ? "Detener" : "Iniciar",
    disabled: !versions.length,
    onclick: () => run("toggle", { service: key, on: !on }),
  });
  return el("div", { className: "row" }, name, el("small", { textContent: info }), button);
}

// PHP, Composer y Node son comandos: solo se elige la versión.
function versionRow(tool, label, s) {
  const versions = s[tool + "_versions"];
  const select = el("select", {
    disabled: !versions.length,
    onchange: (e) => run("set_version", { tool, version: e.target.value }),
  }, ...versions.map((v) => el("option", { value: v, textContent: v, selected: v === s[tool + "_version"] })));
  return el("div", { className: "row" }, el("strong", { textContent: label }), versions.length ? select : el("small", { textContent: "no instalado" }));
}

async function refresh() {
  if (busy) return;
  const s = await invoke("status");
  const snapshot = JSON.stringify(s);
  // Solo redibujar si algo cambió, para no cerrar el selector de versión.
  if (snapshot !== last) {
    last = snapshot;
    $("services").replaceChildren(...Object.keys(NAMES).map((k) => serviceRow(k, s)));
    $("versions").replaceChildren(versionRow("php", "PHP", s), versionRow("composer", "Composer", s), versionRow("node", "Node", s));
    const port = s.http_port === 80 ? "" : `:${s.http_port}`;
    $("projects").replaceChildren(...(s.projects.length
      ? s.projects.map((p) => el("li", {},
          el("div", {}, el("strong", { textContent: p.name }), " ", el("small", { textContent: p.domain + port })),
          el("button", { textContent: "Abrir", onclick: () => run("open_project", { name: p.name }) })))
      : [el("li", { className: "empty", textContent: "Pon una carpeta dentro de www para verla aquí." })]));
    $("domains").hidden = !s.dns_ok || s.domains_work;
    // hosts queda solo como respaldo si no se pudo abrir el DNS.
    $("hosts").hidden = s.dns_ok || s.hosts_synced;
    $("dns-warning").hidden = s.dns_ok;
    $("root").textContent = s.root;
  }
  const log = await invoke("read_log", { name: $("log-name").value });
  if ($("log").textContent !== log) {
    $("log").textContent = log;
    $("log").scrollTop = $("log").scrollHeight;
  }
}

$("start-all").onclick = async () => {
  await run("start_all");
};
$("stop-all").onclick = () => run("stop_all");
$("terminal").onclick = () => run("terminal");
$("hosts").onclick = () => run("apply_hosts");
$("domains").onclick = () => run("enable_domains");
$("www").onclick = () => run("open_www");
$("log-name").onchange = refresh;

refresh();
setInterval(refresh, 2000);
