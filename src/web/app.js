// Settings page of Maptorium GPS Gate. No framework and no build step: the gate
// embeds this file. Everything from the gate (port names, NMEA, errors) is put on
// the page as text, never as HTML.
"use strict";

const STRINGS = {
  en: {
    receiving: "Receiving NMEA", no_data: "No NMEA data", offline: "Gate not reachable",
    logout: "Log out",
    status: "Status", status_lead: "Live, refreshed every second.",
    input: "Input", sentences: "Sentences", invalid_lines: "Invalid lines",
    last_sentence: "Last sentence", position: "Position", speed: "Speed", course: "Course",
    satellites: "Satellites", hdop: "HDOP", altitude: "Altitude", utc: "UTC",
    no_fix: "no position fix", ago: "{n} s ago", never: "never", kn: "kn", m: "m",
    nmea: "Incoming NMEA", nmea_lead: "The latest lines as received; red ones fail the checksum.",
    nmea_empty: "Nothing received yet.",
    outputs: "Outputs", outputs_state: "Output state", outputs_lead: "Every valid sentence goes to each of them.",
    th_type: "Type", th_where: "Where", th_state: "State", th_clients: "Clients",
    starting: "starting", no_outputs: "No outputs.",
    "in.serial": "Serial GPS (COM / USB)", "in.tcp_client": "TCP client", "in.udp": "UDP listener",
    "in.file": "Replay an NMEA log", "in.http_json": "HTTP JSON (FOS Bridge)",
    "out.tcp_server": "TCP server (Maptorium)", "out.udp": "UDP", "out.serial": "Serial port",
    "out.virtual_serial": "Virtual serial port (Linux)", "out.file": "Log file",
    "out.gpsd": "gpsd server (OpenCPN, Navit, cgps…)",
    input_lead: "Where NMEA comes from. One source at a time.",
    outputs_edit_lead: "Where NMEA goes. Maptorium connects to the TCP server.",
    add_output: "Add output", remove: "Remove",
    "f.port": "Port", "f.baud_rate": "Baud rate", "f.host": "Host", "f.bind": "Listen on",
    "f.target": "Send to", "f.path": "File", "f.interval_ms": "Interval, ms", "f.link": "Link path",
    "f.url": "URL", "f.accept_invalid_certs": "Accept a self-signed certificate",
    "f.latitude": "Latitude at", "f.longitude": "Longitude at", "f.speed_knots": "Speed (knots) at",
    "f.course": "Course over ground at", "f.heading": "Heading at",
    "f.http_bind": "Settings page address", "f.no_data_timeout_secs": "No-data timeout, s",
    auto_port: "Auto: scan USB ports", auto_baud: "Auto", refresh_ports: "Refresh ports",
    "h.addr": "address:port, e.g. 0.0.0.0:2947",
    "h.udp_target": "255.255.255.255 sends to the whole network",
    "h.virtual_serial": "Programs open this path as a serial port",
    "h.url": "Polled every interval; the answer becomes $GPRMC and $HEHDT",
    "h.insecure": "FOS Bridge serves one; use only for a device on your own network",
    "h.pointer": "JSON Pointer to a number in decimal degrees, e.g. /lat/value",
    "h.opt_pointer": "JSON Pointer; leave empty if the device does not send it",
    "h.gpsd": "gpsd clients look on 127.0.0.1:2947; that port must be free of a TCP server output and of a system gpsd",
    "h.windows_serial": "COM3, or one end of a com0com pair",
    "h.http_bind": "127.0.0.1 — this computer only; 0.0.0.0 — the whole network (set a password). Applies after the gate restarts.",
    "h.timeout": "The tray icon turns red after this long without data.",
    general: "General", general_lead: "The gate itself.",
    unsaved: "Unsaved changes", saved: "Saved and applied.", save: "Save and apply", revert: "Revert",
    restart_note: "Saved. The new settings page address applies after the gate restarts.",
    fix_fields: "Fix the highlighted fields first (see the tabs marked with a dot).",
    security: "Admin password",
    no_password: "No password is set: anyone who opens this page can change the settings.",
    password_set: "A password is set: changing settings needs a login.",
    new_password: "New password", repeat_password: "Repeat it",
    set_password: "Set password", change_password: "Change password", remove_password: "Remove password",
    confirm_remove: "Remove the password? Anyone who opens this page will be able to change the settings.",
    mismatch: "The passwords differ.", too_short: "At least {n} characters.",
    password_saved: "Password saved.", password_removed: "Password removed.",
    login: "Log in", login_lead: "Enter the admin password to change the settings.",
    password: "Password", wrong_password: "Wrong password.",
    "tab.status": "Status", "tab.input": "Input", "tab.outputs": "Outputs", "tab.general": "General",
    "tab.security": "Password",
    autostart: "Autostart", autostart_lead: "Applies at once; no need to save.",
    autostart_box: "Start the gate when I log in to this computer",
    autostart_on: "The gate will start when you log in.", autostart_off: "Autostart is off.",
    autostart_unsupported: "This system has no autostart the gate can set.",
  },
  ru: {
    receiving: "NMEA поступает", no_data: "Нет данных NMEA", offline: "Гейт недоступен",
    logout: "Выйти",
    status: "Состояние", status_lead: "Обновляется каждую секунду.",
    input: "Источник", sentences: "Сообщений", invalid_lines: "Битых строк",
    last_sentence: "Последнее", position: "Координаты", speed: "Скорость", course: "Курс",
    satellites: "Спутники", hdop: "HDOP", altitude: "Высота", utc: "UTC",
    no_fix: "нет фиксации", ago: "{n} с назад", never: "ещё не было", kn: "уз", m: "м",
    nmea: "Входящий NMEA", nmea_lead: "Последние строки как пришли; красные не прошли контрольную сумму.",
    nmea_empty: "Пока ничего не пришло.",
    outputs: "Выходы", outputs_state: "Состояние выходов", outputs_lead: "Каждое корректное сообщение уходит во все выходы.",
    th_type: "Тип", th_where: "Куда", th_state: "Состояние", th_clients: "Клиенты",
    starting: "запуск", no_outputs: "Выходов нет.",
    "in.serial": "GPS на COM / USB-порту", "in.tcp_client": "TCP-клиент", "in.udp": "Приём по UDP",
    "in.file": "Проигрывать NMEA-лог", "in.http_json": "HTTP JSON (FOS Bridge)",
    "out.tcp_server": "TCP-сервер (Maptorium)", "out.udp": "UDP", "out.serial": "COM-порт",
    "out.virtual_serial": "Виртуальный COM-порт (Linux)", "out.file": "Лог-файл",
    "out.gpsd": "gpsd-сервер (OpenCPN, Navit, cgps…)",
    input_lead: "Откуда брать NMEA. Источник один.",
    outputs_edit_lead: "Куда отдавать NMEA. Maptorium подключается к TCP-серверу.",
    add_output: "Добавить выход", remove: "Удалить",
    "f.port": "Порт", "f.baud_rate": "Скорость", "f.host": "Хост", "f.bind": "Слушать на",
    "f.target": "Отправлять на", "f.path": "Файл", "f.interval_ms": "Интервал, мс", "f.link": "Путь ссылки",
    "f.url": "URL", "f.accept_invalid_certs": "Принимать самоподписанный сертификат",
    "f.latitude": "Широта в", "f.longitude": "Долгота в", "f.speed_knots": "Скорость (узлы) в",
    "f.course": "Путевой угол в", "f.heading": "Курс в",
    "f.http_bind": "Адрес страницы настроек", "f.no_data_timeout_secs": "Тайм-аут без данных, с",
    auto_port: "Авто: искать на USB-портах", auto_baud: "Авто", refresh_ports: "Обновить порты",
    "h.addr": "адрес:порт, например 0.0.0.0:2947",
    "h.udp_target": "255.255.255.255 — рассылка на всю сеть",
    "h.virtual_serial": "Программы открывают этот путь как COM-порт",
    "h.url": "Опрашивается с заданным интервалом; ответ превращается в $GPRMC и $HEHDT",
    "h.insecure": "Такой у FOS Bridge; включайте только для устройства в своей сети",
    "h.pointer": "JSON Pointer на число в десятичных градусах, например /lat/value",
    "h.opt_pointer": "JSON Pointer; оставьте пустым, если устройство этого не отдаёт",
    "h.gpsd": "Клиенты gpsd ищут 127.0.0.1:2947; этот порт не должен быть занят TCP-сервером или системным gpsd",
    "h.windows_serial": "COM3 или один конец пары com0com",
    "h.http_bind": "127.0.0.1 — только этот компьютер; 0.0.0.0 — вся сеть (задайте пароль). Применится после перезапуска гейта.",
    "h.timeout": "Через столько секунд без данных иконка в трее станет красной.",
    general: "Общие", general_lead: "Настройки самого гейта.",
    unsaved: "Есть несохранённые изменения", saved: "Сохранено и применено.", save: "Сохранить и применить", revert: "Отменить",
    restart_note: "Сохранено. Новый адрес страницы настроек заработает после перезапуска гейта.",
    fix_fields: "Сначала исправьте выделенные поля (вкладки с точкой).",
    security: "Пароль администратора",
    no_password: "Пароль не задан: любой, кто откроет эту страницу, может менять настройки.",
    password_set: "Пароль задан: для изменения настроек нужен вход.",
    new_password: "Новый пароль", repeat_password: "Повторите",
    set_password: "Задать пароль", change_password: "Сменить пароль", remove_password: "Убрать пароль",
    confirm_remove: "Убрать пароль? Тогда любой, кто откроет эту страницу, сможет менять настройки.",
    mismatch: "Пароли не совпадают.", too_short: "Минимум {n} символа.",
    password_saved: "Пароль сохранён.", password_removed: "Пароль убран.",
    login: "Войти", login_lead: "Введите пароль администратора, чтобы менять настройки.",
    password: "Пароль", wrong_password: "Неверный пароль.",
    "tab.status": "Состояние", "tab.input": "Источник", "tab.outputs": "Выходы", "tab.general": "Общие",
    "tab.security": "Пароль",
    autostart: "Автозапуск", autostart_lead: "Применяется сразу, сохранять не нужно.",
    autostart_box: "Запускать гейт при входе в систему",
    autostart_on: "Гейт будет запускаться при входе в систему.", autostart_off: "Автозапуск выключен.",
    autostart_unsupported: "На этой системе гейт не может настроить автозапуск.",
  },
};
const LANG = /^(ru|uk|be)\b/i.test(navigator.language || "") ? "ru" : "en";
document.documentElement.lang = LANG;
function t(key, vars) {
  let text = STRINGS[LANG][key] ?? STRINGS.en[key] ?? key;
  for (const [k, v] of Object.entries(vars || {})) text = text.replace(`{${k}}`, v);
  return text;
}

/** Element builder; children become text nodes unless they are nodes already. */
function h(tag, props, ...children) {
  const el = document.createElement(tag);
  for (const [key, value] of Object.entries(props || {})) {
    if (value == null || value === false) continue;
    if (key.startsWith("on")) el.addEventListener(key.slice(2), value);
    else if (key === "class") el.className = value;
    else if (key === "value" || key === "checked" || key === "selected") el[key] = value;
    else el.setAttribute(key, value === true ? "" : value);
  }
  for (const child of children.flat(Infinity)) {
    if (child == null || child === false) continue;
    el.append(child instanceof Node ? child : String(child));
  }
  return el;
}

async function call(method, url, body) {
  const init = { method, headers: {} };
  if (body !== undefined) {
    init.headers["Content-Type"] = "application/json";
    init.body = JSON.stringify(body);
  }
  const response = await fetch(url, init);
  const text = await response.text();
  if (!response.ok) {
    const error = new Error(text || response.statusText);
    error.status = response.status;
    throw error;
  }
  return text ? JSON.parse(text) : null;
}

// ---- Config shape: mirrors InputConfig / OutputConfig in src/config.rs ----

const BAUD_RATES = [4800, 9600, 19200, 38400, 57600, 115200];

const INPUTS = {
  serial: { make: () => ({ type: "serial", port: null, baud_rate: null }),
    fields: [["port", "port_auto"], ["baud_rate", "baud_auto"]] },
  tcp_client: { make: () => ({ type: "tcp_client", host: "127.0.0.1", port: 2947 }),
    fields: [["host", "text"], ["port", "tcp_port"]] },
  udp: { make: () => ({ type: "udp", bind: "0.0.0.0:10110" }), fields: [["bind", "addr"]] },
  http_json: { make: () => ({ type: "http_json",
      url: "https://192.168.83.100:8921/api/dms/v1.0/request?type=vessel.navdata_request&local=true",
      interval_ms: 1000, accept_invalid_certs: true, latitude: "/lat/value", longitude: "/lon/value",
      speed_knots: "/sog/value", course: "/cog/value", heading: "/hdg/value" }),
    fields: [["url", "url", "h.url"], ["interval_ms", "positive"], ["accept_invalid_certs", "check", "h.insecure"],
      ["latitude", "pointer", "h.pointer"], ["longitude", "pointer", "h.pointer"],
      ["speed_knots", "opt_pointer", "h.opt_pointer"], ["course", "opt_pointer", "h.opt_pointer"],
      ["heading", "opt_pointer", "h.opt_pointer"]] },
  file: { make: () => ({ type: "file", path: "", interval_ms: 1000 }),
    fields: [["path", "text"], ["interval_ms", "positive"]] },
};
const OUTPUTS = {
  tcp_server: { make: () => ({ type: "tcp_server", bind: "0.0.0.0:2947" }), fields: [["bind", "addr"]] },
  gpsd: { make: () => ({ type: "gpsd", bind: "127.0.0.1:2947" }), fields: [["bind", "addr", "h.gpsd"]] },
  udp: { make: () => ({ type: "udp", target: "255.255.255.255:10110" }),
    fields: [["target", "addr", "h.udp_target"]] },
  serial: { make: () => ({ type: "serial", port: "", baud_rate: 4800 }),
    fields: [["port", "port_text", "h.windows_serial"], ["baud_rate", "baud"]] },
  virtual_serial: { make: () => ({ type: "virtual_serial", link: "/tmp/ttyGPS0" }),
    fields: [["link", "text", "h.virtual_serial"]] },
  file: { make: () => ({ type: "file", path: "" }), fields: [["path", "text"]] },
};

const ADDRESS = /^(\d{1,3}(\.\d{1,3}){3}|\[[0-9a-fA-F:.]+\]):\d{1,5}$/;
const VALID = {
  text: (v) => typeof v === "string" && v.trim() !== "",
  port_text: (v) => typeof v === "string" && v.trim() !== "",
  addr: (v) => typeof v === "string" && ADDRESS.test(v.trim()),
  tcp_port: (v) => Number.isInteger(v) && v >= 1 && v <= 65535,
  positive: (v) => Number.isInteger(v) && v >= 1,
  url: (v) => typeof v === "string" && /^https?:\/\/\S+$/.test(v.trim()),
  pointer: (v) => typeof v === "string" && v.startsWith("/"),
  opt_pointer: (v) => v === null || (typeof v === "string" && v.startsWith("/")),
  check: (v) => typeof v === "boolean",
};

// ---- State ----

const state = {
  session: null,   // { password_set, admin, logged_in, min_password_len }
  saved: null,     // config as the gate has it
  draft: null,     // config being edited
  ports: [],
  saveMessage: null,
  tab: "status",
  status: null,    // last /api/status, or null while the gate is unreachable
  lines: [],
  autostart: null, // { supported, enabled }
};

/** Checks every tab's fields, not only the one on screen. */
function draftValid(config) {
  const ok = (object, fields) => fields.every(([key, kind]) => !VALID[kind] || VALID[kind](object[key]));
  return ok(config.input, INPUTS[config.input.type].fields)
    && config.outputs.every((output) => ok(output, OUTPUTS[output.type].fields))
    && VALID.addr(config.http_bind) && VALID.positive(config.no_data_timeout_secs);
}

const clone = (value) => JSON.parse(JSON.stringify(value));
const dirty = () => JSON.stringify(state.draft) !== JSON.stringify(state.saved);

// ---- Status (open to everyone, refreshed every second) ----

function checksumOk(line) {
  const match = /^[$!](.*)\*([0-9A-Fa-f]{2})$/.exec(line);
  if (!match) return false;
  let sum = 0;
  for (const ch of match[1]) sum ^= ch.charCodeAt(0);
  return sum === parseInt(match[2], 16);
}

function linkView(link) {
  if (link.state === "up") return [h("span", { class: "dot up" }), link.detail];
  if (link.state === "down") return [h("span", { class: "dot down" }), link.error];
  return [h("span", { class: "dot" }), t("starting")];
}

function whereOf(output) {
  if (output.type === "serial") return `${output.port} @ ${output.baud_rate}`;
  return output.bind ?? output.target ?? output.link ?? output.path ?? "";
}

const fmt = (value, digits, unit) =>
  value == null ? "—" : `${value.toFixed(digits)}${unit ? " " + unit : ""}`;

function utcOf(fix) {
  if (!fix.time) return "—";
  const time = fix.time.replace(/^(\d\d)(\d\d)(\d\d).*/, "$1:$2:$3");
  const d = /^(\d\d)(\d\d)(\d\d)$/.exec(fix.date || "");
  // Two-digit year: receivers from before 2000 are the only ones sending 80-99.
  const date = d ? `${Number(d[3]) >= 80 ? "19" : "20"}${d[3]}-${d[2]}-${d[1]} ` : "";
  return date + time;
}

function updatePill() {
  const status = state.status;
  const pill = document.getElementById("state");
  pill.className = "state " + (status ? (status.receiving ? "on" : "off") : "");
  pill.textContent = status ? t(status.receiving ? "receiving" : "no_data") : t("offline");
}

function statusPanel(previousLog) {
  const status = state.status;
  if (!status) return [h("div", { class: "card" }, h("p", { class: "note" }, t("offline")))];
  const fix = status.fix;
  const position = fix.valid && fix.latitude != null
    ? `${fix.latitude.toFixed(6)}, ${fix.longitude.toFixed(6)}` : t("no_fix");
  const age = status.last_sentence_age_ms == null ? t("never")
    : t("ago", { n: (status.last_sentence_age_ms / 1000).toFixed(1) });
  const facts = [
    ["input", linkView(status.input)], ["last_sentence", age],
    ["sentences", status.sentences], ["invalid_lines", status.invalid_lines],
    ["position", position], ["speed", fmt(fix.speed_knots, 1, t("kn"))],
    ["course", fmt(fix.course, 1, "°")], ["satellites", fix.satellites ?? "—"],
    ["hdop", fmt(fix.hdop, 1)], ["altitude", fmt(fix.altitude, 1, t("m"))], ["utc", utcOf(fix)],
  ];
  const lines = state.lines;
  const log = h("pre", { class: "log" },
    lines.length ? lines.map((line) => h("span", { class: checksumOk(line) ? null : "bad" }, line + "\n"))
      : t("nmea_empty"));
  // Stay at the bottom unless the reader scrolled up.
  const follow = !previousLog
    || previousLog.scrollTop + previousLog.clientHeight >= previousLog.scrollHeight - 4;
  requestAnimationFrame(() => {
    log.scrollTop = follow ? log.scrollHeight : previousLog.scrollTop;
  });

  const rows = status.outputs.map((o, i) => h("tr", {},
    h("td", {}, i + 1), h("td", {}, t("out." + o.config.type)),
    h("td", { class: "mono" }, whereOf(o.config)),
    h("td", { class: o.link.state === "down" ? "error" : null }, linkView(o.link)),
    h("td", {}, ["tcp_server", "gpsd"].includes(o.config.type) ? o.clients : "—")));

  return [h("div", { class: "grid" },
    h("div", { class: "card" }, h("h2", {}, t("status")), h("p", { class: "lead" }, t("status_lead")),
      h("dl", { class: "facts" }, facts.map(([k, v]) => [h("dt", {}, t(k)), h("dd", {}, v)]))),
    h("div", { class: "card" }, h("h2", {}, t("nmea")), h("p", { class: "lead" }, t("nmea_lead")), log),
    h("div", { class: "card wide" }, h("h2", {}, t("outputs_state")), h("p", { class: "lead" }, t("outputs_lead")),
      rows.length ? h("table", {}, h("thead", {}, h("tr", {}, ["#", t("th_type"), t("th_where"), t("th_state"),
        t("th_clients")].map((x) => h("th", {}, x)))), h("tbody", {}, rows)) : h("p", {}, t("no_outputs"))))];
}

async function pollStatus() {
  try {
    [state.status, state.lines] = await Promise.all([call("GET", "/api/status"), call("GET", "/api/nmea")]);
  } catch {
    state.status = null;
  }
  updatePill();
  // Only the status tab redraws every second; forms on other tabs keep their focus.
  if (state.tab === "status") renderPanel();
}

// ---- Field editors: each writes straight into the draft object ----

function field(object, key, kind, hint) {
  const changed = (input, value) => {
    object[key] = value;
    input.classList.toggle("invalid", VALID[kind] ? !VALID[kind](value) : false);
    updateSaveBar();
  };
  if (kind === "check") return checkField(object, key, hint, changed);
  let control;
  if (kind === "port_auto" || kind === "baud_auto" || kind === "baud") {
    const choices = kind === "port_auto"
      ? [[null, t("auto_port")], ...state.ports.map((p) => [p.name, p.description ? `${p.name} — ${p.description}` : p.name])]
      : [...(kind === "baud_auto" ? [[null, t("auto_baud")]] : []), ...BAUD_RATES.map((b) => [b, String(b)])];
    if (object[key] != null && !choices.some(([v]) => v === object[key])) choices.push([object[key], String(object[key])]);
    control = h("select", { onchange: (e) => changed(e.target, choices[e.target.selectedIndex][0]) },
      choices.map(([value, label]) => h("option", { selected: value === object[key] }, label)));
  } else {
    const numeric = kind === "tcp_port" || kind === "positive";
    const listId = kind === "port_text" ? "serial-ports" : null;
    control = h("input", {
      type: numeric ? "number" : "text", value: object[key] ?? "", list: listId,
      spellcheck: "false", autocomplete: "off",
      oninput: (e) => changed(e.target, inputValue(kind, e.target.value)),
    });
    if (VALID[kind] && !VALID[kind](object[key])) control.classList.add("invalid");
  }
  const help = hint ?? (kind === "addr" ? "h.addr" : null);
  return h("label", { class: "field" }, t("f." + key), control, help ? h("small", {}, t(help)) : null);
}

/** What a text box holds, as the config wants it: numbers, or null for an empty optional. */
function inputValue(kind, text) {
  if (kind === "tcp_port" || kind === "positive") return text === "" ? null : Number(text);
  if (kind === "opt_pointer") return text === "" ? null : text;
  return text;
}

function checkField(object, key, hint, changed) {
  const box = h("input", { type: "checkbox", checked: object[key], onchange: (e) => changed(e.target, e.target.checked) });
  return h("div", { class: "field" }, h("label", { class: "check" }, box, t("f." + key)), hint ? h("small", {}, t(hint)) : null);
}

function typeSelect(kinds, prefix, current, onPick) {
  return h("select", { onchange: (e) => onPick(e.target.value) },
    Object.keys(kinds).map((type) => h("option", { value: type, selected: type === current }, t(prefix + type))));
}

// ---- Settings (need admin) ----

function inputCard() {
  const input = state.draft.input;
  const fields = INPUTS[input.type].fields.map(([key, kind, hint]) => field(input, key, kind, hint));
  return h("div", { class: "card" }, h("h2", {}, t("input")), h("p", { class: "lead" }, t("input_lead")),
    h("div", { class: "fields" },
      h("label", { class: "field" }, t("th_type"), typeSelect(INPUTS, "in.", input.type, (type) => {
        state.draft.input = INPUTS[type].make();
        renderPanel();
      })),
      fields),
    input.type === "serial"
      ? h("div", { class: "row" }, h("button", { type: "button", onclick: refreshPorts }, t("refresh_ports"))) : null);
}

function outputsCard() {
  const outputs = state.draft.outputs;
  const items = outputs.map((output, index) => h("div", { class: "output" },
    h("div", { class: "output-head" },
      typeSelect(OUTPUTS, "out.", output.type, (type) => {
        outputs[index] = OUTPUTS[type].make();
        renderPanel();
      }),
      h("span", { class: "spacer" }),
      h("button", { type: "button", class: "danger", onclick: () => {
        outputs.splice(index, 1);
        renderPanel();
      } }, t("remove"))),
    h("div", { class: "fields" }, OUTPUTS[output.type].fields.map(([key, kind, hint]) => field(output, key, kind, hint)))));
  return h("div", { class: "card" }, h("h2", {}, t("outputs")), h("p", { class: "lead" }, t("outputs_edit_lead")),
    items,
    h("button", { type: "button", onclick: () => {
      outputs.push(OUTPUTS.tcp_server.make());
      renderPanel();
    } }, t("add_output")));
}

function generalCard() {
  return h("div", { class: "card" }, h("h2", {}, t("general")), h("p", { class: "lead" }, t("general_lead")),
    h("div", { class: "fields" },
      field(state.draft, "http_bind", "addr", "h.http_bind"),
      field(state.draft, "no_data_timeout_secs", "positive", "h.timeout")));
}

function autostartCard() {
  const info = state.autostart;
  const message = h("span", { class: "msg" });
  if (!info?.supported) {
    return h("div", { class: "card" }, h("h2", {}, t("autostart")), h("p", { class: "note" }, t("autostart_unsupported")));
  }
  const box = h("input", { type: "checkbox", checked: info.enabled, onchange: async () => {
    box.disabled = true;
    try {
      state.autostart = await call("PUT", "/api/autostart", { enabled: box.checked });
      message.className = "msg ok";
      message.textContent = t(state.autostart.enabled ? "autostart_on" : "autostart_off");
    } catch (error) {
      if (error.status === 401) return start();
      box.checked = !box.checked;
      message.className = "msg error";
      message.textContent = error.message;
    }
    box.disabled = false;
  } });
  return h("div", { class: "card" }, h("h2", {}, t("autostart")), h("p", { class: "lead" }, t("autostart_lead")),
    h("label", { class: "check" }, box, t("autostart_box")),
    h("div", { class: "row" }, message));
}

function saveBar() {
  return h("div", { class: "savebar", id: "savebar" },
    h("span", { class: "msg", id: "save-msg" }),
    h("span", { class: "spacer" }),
    h("button", { type: "button", id: "revert", onclick: () => {
      state.draft = clone(state.saved);
      state.saveMessage = null;
      renderPanel();
    } }, t("revert")),
    h("button", { type: "button", class: "primary", id: "save", onclick: save }, t("save")));
}

function updateSaveBar() {
  const bar = document.getElementById("savebar");
  if (!bar) return renderTabs();
  const changed = dirty();
  const message = document.getElementById("save-msg");
  if (changed) {
    message.className = "msg";
    message.textContent = t("unsaved");
  } else if (state.saveMessage) {
    message.className = "msg " + state.saveMessage.kind;
    message.textContent = state.saveMessage.text;
  } else {
    message.textContent = "";
  }
  if (state.saveMessage?.kind === "error" && changed) {
    message.className = "msg error";
    message.textContent = state.saveMessage.text;
  }
  bar.hidden = !changed && !state.saveMessage;
  document.getElementById("save").disabled = !changed;
  document.getElementById("revert").disabled = !changed;
  renderTabs();
}

async function save() {
  if (!draftValid(state.draft)) {
    state.saveMessage = { kind: "error", text: t("fix_fields") };
    return updateSaveBar();
  }
  const button = document.getElementById("save");
  button.disabled = true;
  const bindChanged = state.draft.http_bind !== state.saved.http_bind;
  try {
    state.saved = await call("PUT", "/api/config", state.draft);
    state.draft = clone(state.saved);
    state.saveMessage = { kind: "ok", text: t(bindChanged ? "restart_note" : "saved") };
  } catch (error) {
    if (error.status === 401) return start();
    state.saveMessage = { kind: "error", text: error.message };
  }
  updateSaveBar();
}

function securityCard() {
  const min = state.session.min_password_len;
  const first = h("input", { type: "password", autocomplete: "new-password" });
  const second = h("input", { type: "password", autocomplete: "new-password" });
  const message = h("span", { class: "msg" });
  const say = (kind, text) => {
    message.className = "msg " + kind;
    message.textContent = text;
  };
  const setPassword = async () => {
    if (first.value.length < min) return say("error", t("too_short", { n: min }));
    if (first.value !== second.value) return say("error", t("mismatch"));
    try {
      await call("PUT", "/api/password", { password: first.value });
      await start(t("password_saved"));
    } catch (error) {
      say("error", error.message);
    }
  };
  const removePassword = async () => {
    if (!confirm(t("confirm_remove"))) return;
    try {
      await call("DELETE", "/api/password");
      await start(t("password_removed"));
    } catch (error) {
      say("error", error.message);
    }
  };
  const set = state.session.password_set;
  return h("div", { class: "card", id: "security" }, h("h2", {}, t("security")),
    h("p", { class: "note" }, t(set ? "password_set" : "no_password")),
    h("form", { onsubmit: (e) => { e.preventDefault(); setPassword(); } },
      h("div", { class: "fields" },
        h("label", { class: "field" }, t("new_password"), first),
        h("label", { class: "field" }, t("repeat_password"), second)),
      h("div", { class: "row" },
        h("button", { type: "submit", class: set ? null : "primary" }, t(set ? "change_password" : "set_password")),
        set ? h("button", { type: "button", class: "danger", onclick: removePassword }, t("remove_password")) : null,
        message)));
}

function loginCard() {
  const password = h("input", { type: "password", autocomplete: "current-password", autofocus: true });
  const message = h("span", { class: "msg error" });
  const button = h("button", { type: "submit", class: "primary" }, t("login"));
  return h("div", { class: "card login" }, h("h2", {}, t("login")), h("p", { class: "lead" }, t("login_lead")),
    h("form", { onsubmit: async (e) => {
      e.preventDefault();
      button.disabled = true;
      try {
        await call("POST", "/api/login", { password: password.value });
        await start();
      } catch (error) {
        message.textContent = error.status === 401 ? t("wrong_password") : error.message;
        button.disabled = false;
        password.select();
      }
    } },
      h("label", { class: "field" }, t("password"), password),
      h("div", { class: "row" }, button, message)));
}

const TABS = [
  { id: "status", label: "tab.status" },
  { id: "input", label: "tab.input", admin: true, part: (c) => c.input },
  { id: "outputs", label: "tab.outputs", admin: true, part: (c) => c.outputs },
  { id: "general", label: "tab.general", admin: true,
    part: (c) => [c.http_bind, c.no_data_timeout_secs] },
  { id: "security", label: "tab.security", admin: true },
];

function tabDirty(tab) {
  if (!tab.part || !state.draft || !state.saved) return false;
  return JSON.stringify(tab.part(state.draft)) !== JSON.stringify(tab.part(state.saved));
}

function renderTabs() {
  document.getElementById("tabs").replaceChildren(...TABS.map((tab) =>
    h("a", { href: "#" + tab.id, role: "tab", class: "tab" + (tab.id === state.tab ? " active" : ""),
      "aria-selected": tab.id === state.tab ? "true" : "false" },
      t(tab.label), tabDirty(tab) ? h("span", { class: "changed", title: t("unsaved") }) : null)));
}

function renderPanel() {
  renderTabs();
  document.getElementById("logout").hidden = !state.session?.logged_in;
  const panel = document.getElementById("panel");
  const tab = TABS.find((x) => x.id === state.tab);
  if (tab.id === "status") return panel.replaceChildren(...statusPanel(panel.querySelector(".log")));
  if (!state.session) return panel.replaceChildren();
  if (tab.admin && !state.session.admin) {
    panel.replaceChildren(loginCard());
    return panel.querySelector("input").focus();
  }
  const saving = tab.part ? [saveBar()] : [];
  const body = {
    input: () => [inputCard()],
    outputs: () => [h("datalist", { id: "serial-ports" }, state.ports.map((p) => h("option", { value: p.name }))),
      outputsCard()],
    general: () => [generalCard(), autostartCard()],
    security: () => [securityCard()],
  }[tab.id]();
  panel.replaceChildren(...body, ...saving);
  if (saving.length) updateSaveBar();
}

function showTab() {
  const wanted = location.hash.slice(1);
  state.tab = TABS.some((x) => x.id === wanted) ? wanted : "status";
  state.saveMessage = null;
  renderPanel();
}

async function refreshPorts() {
  try {
    state.ports = await call("GET", "/api/serial-ports");
  } catch {
    state.ports = [];
  }
  if (state.draft && state.tab !== "status") renderPanel();
}

/** Loads the session, and the config when allowed; `note` shows under the password form. */
async function start(note) {
  state.session = await call("GET", "/api/session");
  if (state.session.admin) {
    const [config, autostart] = await Promise.all([
      call("GET", "/api/config"), call("GET", "/api/autostart"), refreshPorts()]);
    state.saved = config;
    state.autostart = autostart;
    if (!state.draft || !dirty()) state.draft = clone(config);
  }
  renderPanel();
  if (note) {
    const message = document.querySelector("#security .msg");
    if (message) {
      message.className = "msg ok";
      message.textContent = note;
    }
  }
}

document.getElementById("logout").textContent = t("logout");
document.getElementById("logout").addEventListener("click", async () => {
  await call("POST", "/api/logout");
  state.draft = null;
  await start();
});

window.addEventListener("hashchange", showTab);
showTab();
pollStatus();
setInterval(pollStatus, 1000);
start().catch(() => renderPanel());
