import { useRef, useState, type PointerEvent } from "react";
import type { Config, MenuBarLayout } from "./config";
import { Card, Row, Segmented, Select, Slider, Toggle } from "./controls";
import { defaultLayout, layoutFrom, moveItem, visibility } from "./menu-layout";

const items: Record<string, [string, string, string]> = {
  widgets: ["小组件", "Widgets", "\ue8a9"],
  taskView: ["任务视图", "Task View", "\ue7c4"],
  overflow: ["收纳菜单", "Hidden icons", "\ue70e"],
  tray: ["应用托盘图标", "Tray apps", "\ue8b7"],
  input: ["输入法", "Input sources", "\ue765"],
  accessories: ["外设", "Accessories", "\ue772"],
  mouse: ["鼠标", "Mouse", "\ue962"],
  headset: ["耳机", "Headphones", "\ue7f6"],
  keyboard: ["键盘", "Keyboard", "\ue765"],
  power: ["电池与电源", "Power", "\ue83f"],
  display: ["显示器", "Displays", "\ue7f4"],
  sound: ["声音", "Sound", "\ue995"],
  network: ["网络", "Network", "\ue701"],
  wifi: ["Wi-Fi", "Wi-Fi", "\ue701"],
  bluetooth: ["蓝牙", "Bluetooth", "\ue702"],
  search: ["搜索", "Search", "\ue721"],
  camera: ["摄像头", "Camera", "\ue714"],
  microphone: ["麦克风", "Microphone", "\ue720"],
  center: ["控制中心", "Control Center", "\ue9e9"],
  clock: ["日期和时间", "Date & time", "\ue823"],
  notifications: ["通知", "Notifications", "\uea8f"],
  media: ["正在播放", "Now Playing", "\ue768"],
  nearby: ["附近共享", "Nearby sharing", "\ue72d"],
  airplane: ["飞行模式", "Airplane mode", "\ue709"],
  projection: ["投影", "Projection", "\ue8b9"],
  focus: ["专注与通知", "Focus & notifications", "\ue708"],
  audio: ["音频设备", "Audio devices", "\ue7f6"],
  accessibility: ["辅助功能", "Accessibility", "\ue776"],
  privacy: ["隐私", "Privacy", "\ue72e"],
  capture: ["截屏", "Screenshot", "\ue722"],
  record: ["录屏", "Screen recording", "\ue7c8"],
  calendar: ["日历", "Calendar", "\ue787"],
};

type Tab = "status" | "center" | "style";
interface Props {
  config: Config;
  zh: boolean;
  update: (patch: Partial<Config>) => void;
}
interface Drag {
  pointer: number;
  from: string;
  to: string;
}

export function MenuLayoutEditor({ config, zh, update }: Props) {
  const t = (cn: string, en: string) => zh ? cn : en;
  const [tab, setTab] = useState<Tab>("status");
  const drag = useRef<Drag | null>(null);
  const [marker, setMarker] = useState<Drag | null>(null);
  const list = useRef<HTMLOListElement>(null);
  const value = layoutFrom(config.menuBarLayout);
  const set = (patch: Partial<MenuBarLayout>, extra: Partial<Config> = {}) =>
    update({ menuBarLayout: { ...value, ...patch }, ...extra });
  const center = tab === "center";
  const visible = (id: string) => center ? !value.centerHidden.includes(id)
    : id === "notifications" ? !!config.menuBarNotifications
    : !value.hidden.includes(id);
  const rows = center ? value.center : value.order.filter((id) =>
    value.combined ? !["mouse", "keyboard", "headset"].includes(id) : id !== "accessories");
  const label = (id: string) => items[id][zh ? 0 : 1];
  const show = (id: string, state: "auto" | "on" | "off") => {
    if (!center && id === "notifications") {
      set({ hidden: value.hidden.filter((item) => item !== id) }, { menuBarNotifications: state === "on" });
      return;
    }
    set(visibility(value, id, state, center));
  };
  const move = (from: string, to?: string) => {
    if (!to || !rows.includes(from) || !rows.includes(to) || from === to) return;
    if (center) set({ center: moveItem(value.center, from, to) });
    else set({ order: moveItem(value.order, from, to) });
  };
  const cancel = () => { drag.current = null; setMarker(null); };
  const dragMove = (event: PointerEvent<HTMLButtonElement>) => {
    if (!list.current || drag.current?.pointer !== event.pointerId) return;
    const region = list.current.getBoundingClientRect();
    const y = event.clientY;
    if (y < region.top + 24) list.current.scrollTop -= 18;
    if (y > region.bottom - 24) list.current.scrollTop += 18;
    const first = list.current.firstElementChild?.getBoundingClientRect();
    if (!first?.height) return;
    const index = Math.max(0, Math.min(rows.length - 1, Math.floor((y - first.top) / first.height)));
    if (drag.current.to !== rows[index]) {
      drag.current = { ...drag.current, to: rows[index] };
      setMarker(drag.current);
    }
  };
  const heading = t("菜单栏布局", "Menu bar layout");
  const height = t("菜单栏高度", "Bar height");
  const strength = t("背景模糊强度", "Backdrop blur");
  const opacity = t("底色不透明度", "Tint opacity");
  const defaults = t("跟随主题", "Use theme");
  const inherit = t("跟随系统", "System");
  const on = t("显示", "Show"), off = t("隐藏", "Hide");
  const place = t("拖动或用上下方向键调整位置", "Drag or use the arrow keys to reorder");
  const automatic = [{ value: "auto" as const, label: inherit }, { value: "on" as const, label: on }, { value: "off" as const, label: off }];
  const choice = (key: "labels" | "percent" | "animations" | "combined" | "world" | "lunar", title: string, hint?: string) =>
    <Row label={title} hint={hint}>
      <Toggle label={title} checked={value[key]} onChange={(enabled) => set({ [key]: enabled })} />
    </Row>;

  return <Card title={heading}>
    <div className="layout-editor">
      <div className="layout-switch">
        <Segmented<Tab> label={heading} value={tab} onChange={(next) => { cancel(); setTab(next); }} options={[
          { value: "status", label: t("状态图标", "Status icons") },
          { value: "center", label: t("控制中心", "Control Center") },
          { value: "style", label: t("显示与动效", "Appearance") },
        ]} />
      </div>
      {tab !== "style" && <>
        <div className="layout-guide">
          {center ? t("靠前的模块优先排列，关闭的模块可随时加回来。", "Controls fill the panel in order. Turn a control back on to restore it.")
            : t("按菜单栏从左到右排列。仅在有设备或正在使用时显示相应状态。", "Left to right. Device and privacy icons appear only when relevant.")}
        </div>
        <div className="layout-sample" aria-hidden="true" dir="ltr">
          {rows.filter(visible).map((id) =>
            <span key={id} className={id === marker?.from ? "moving" : ""} title={label(id)}>{items[id][2]}</span>)}
        </div>
        <ol ref={list} className="layout-order" aria-label={center ? label("center") : heading}>
          {rows.map((id, i) => {
            const active = visible(id);
            const optional = !center && (id === "widgets" || id === "taskView");
            const target = marker?.to === id && marker.from !== id;
            const up = t("上移", "Move up"), down = t("下移", "Move down");
            return <li key={id} data-off={!active} data-drag={marker?.from === id}
              data-insert={target ? (rows.indexOf(marker.from) < i ? "after" : "before") : undefined}>
              <button type="button" className="layout-handle" title={place} aria-label={label(id) + " · " + place}
                onPointerDown={(event) => {
                  if (event.button !== 0 || !event.isPrimary) return;
                  event.currentTarget.setPointerCapture(event.pointerId);
                  drag.current = { pointer: event.pointerId, from: id, to: id };
                  setMarker(drag.current);
                }}
                onPointerMove={dragMove}
                onPointerUp={(event) => {
                  if (drag.current?.pointer !== event.pointerId) return;
                  move(drag.current.from, drag.current.to);
                  cancel();
                }}
                onLostPointerCapture={cancel} onPointerCancel={cancel}
                onKeyDown={(event) => {
                  if (event.key === "Escape") { cancel(); return; }
                  if (!["ArrowUp", "ArrowDown"].includes(event.key)) return;
                  event.preventDefault();
                  move(id, rows[i + (event.key === "ArrowUp" ? -1 : 1)]);
                  const handle = event.currentTarget;
                  requestAnimationFrame(() => handle.scrollIntoView({ block: "nearest" }));
                }}>
                <svg width="12" height="16" viewBox="0 0 12 16" fill="currentColor" aria-hidden="true">
                  {[3, 9].flatMap(x => [3, 8, 13].map(y => <circle key={x + "-" + y} cx={x} cy={y} r="1.25" />))}
                </svg>
              </button>
              <span className="layout-icon" aria-hidden="true">{items[id][2]}</span>
              <span className="layout-name" title={label(id)}>{label(id)}</span>
              <button type="button" className="layout-step" disabled={!i} title={up} aria-label={up + " " + label(id)} onClick={() => move(id, rows[i - 1])}>↑</button>
              <button type="button" className="layout-step" disabled={i === rows.length - 1} title={down} aria-label={down + " " + label(id)} onClick={() => move(id, rows[i + 1])}>↓</button>
              {optional
                ? <Select label={label(id)} value={!active ? "off" : value.shown.includes(id) ? "on" : "auto"}
                    options={automatic} onChange={(mode) => show(id, mode)} />
                : <Toggle label={label(id)} checked={active} onChange={(enabled) => show(id, enabled ? "on" : "off")} />}
            </li>;
          })}
        </ol>
      </>}
    </div>
    {tab === "status" && choice("combined", t("合并外设图标", "Group accessories"),
      t("将鼠标、耳机和键盘放在同一个菜单里。", "Keep your mouse, headphones and keyboard together."))}
    {tab === "style" && <>
      <Row label={height}><Slider label={height} value={value.height} min={24} max={40} onChange={(height) => set({ height })} /></Row>
      {choice("labels", t("应用名与输入法文字", "App name & input label"))}
      {choice("percent", t("显示电量百分比", "Show battery percentages"))}
      {value.percent && <Row label={t("电脑电池", "Computer battery")}>
        <Select label={t("电脑电池", "Computer battery")} options={automatic}
          value={value.batteryPercent == null ? "auto" : value.batteryPercent ? "on" : "off"}
          onChange={(v) => set({ batteryPercent: v === "auto" ? null : v === "on" })} />
      </Row>}
      <Row label={strength} hint={t("调整系统磨砂层的强度。系统关闭透明效果时，使用实色背景。", "Blend the native blur layer where system transparency is available.")}>
        <Slider label={strength} value={value.blur} min={0} max={100} unit="%" onChange={(blur) => set({ blur })} />
      </Row>
      <Row label={opacity}>
        <Toggle label={defaults} checked={value.opacity == null} onChange={(auto) => set({ opacity: auto ? null : 70 })} />
        <span className="layout-inherit">{defaults}</span>
      </Row>
      {value.opacity != null && <Row label={t("自定义底色", "Custom tint")}>
        <Slider label={opacity} value={value.opacity} min={20} max={100} unit="%" onChange={(opacity) => set({ opacity })} />
      </Row>}
      {choice("animations", t("菜单栏动画", "Menu bar animations"), t("同时遵循系统的减少动画设置。", "Respects reduced motion in Windows."))}
      {choice("lunar", t("日历默认显示农历", "Show lunar dates in Calendar"))}
      {choice("world", t("日历默认显示世界时钟", "Show world clocks in Calendar"))}
    </>}
    <div className="layout-footer">
      <button className="push" type="button" onClick={() => update({
        menuBarLayout: defaultLayout(), menuBarIconSize: 15, menuBarIconSpacing: 16,
      })}>{t("恢复默认布局", "Restore default layout")}</button>
    </div>
  </Card>;
}
