// Compare actual GPUI layout samples against the independent Motion spring.
// Invoke from D:\CodexRust with the event log and CSV from the same run.
"use strict";
const fs = require("node:fs");
const { spring } = require("../../../work/timing/node_modules/motion-dom");
const [eventsPath, layoutPath] = process.argv.slice(2);
if (!eventsPath || !layoutPath) {
  throw Error("Supply a tour event journal and the layout CSV.");
}
function lines(file) {
  return fs.readFileSync(file, "utf8").replace(/^\uFEFF/, "").trim().split(/\r?\n/);
}
const events = lines(eventsPath).map(s => JSON.parse(s));
const csv = lines(layoutPath);
if (csv.shift() !== "elapsed_ms,sidebar_width,panel_width,menu_opacity,composer_offset") {
  throw Error("Unexpected layout log format.");
}
const rows = csv.map(s => s.split(",").map(Number));
if (!rows.length || rows.some((r, i) => r.length !== 5 || !r.every(Number.isFinite) ||
    r[0] < 0 || (i && rows[i-1][0] > r[0]))) {
  throw Error("Missing or invalid layout timestamp.");
}
if (events.length !== 30 || events.some((e, i) =>
    e.index !== i || e.event !== "fixture_state" || !Number.isFinite(e.elapsed_ms) ||
    (i && events[i-1].elapsed_ms > e.elapsed_ms))) {
  throw Error("Unexpected tour timeline.");
}
const quantile = (values, q) => {
  const ordered = values.slice().sort((a,b) => a - b);
  return ordered[Math.floor((ordered.length - 1) * q)];
};
const round = (v, m=100) => Math.round(v*m)/m;
const stops = [0,.086,.2539,.428,.5786,.698,.7879,.8534,.8998,.9323,.9546,.9697,.98,.9868,.9913,.9943,.9963,.9976,.9985,1];
function composer(t) {
  const u=Math.min(1, t)*19, i=Math.min(18, Math.floor(u));
  return stops[i]*(1-u+i)+stops[i+1]*(u-i);
}
function enter(t) {
  if (t<=0 || t>=1) return t;
  let u=t;
  for (let i=0;i<12;i++) {
    const x=.91*u*u*u-.48*u*u+.57*u;
    u=Math.min(1,Math.max(0,u-(x-t)/(2.73*u*u-.96*u+.57)));
  }
  return 1-(1-u)**3;
}
const cases = [
  [1,"close",2,350,false], [4,"hide",1,300,false], [5,"show",1,300,true],
  [11,"models",3,150,true], [16,"submit",4,200,false],
  [19,"browser",2,350,true], [22,"close",2,350,false], [23,"review",2,350,true],
  [29,"browser",2,350,true],
];
const results = cases.map(([index,stage,axis,duration,opening]) => {
  const entry = events[index];
  if (entry.stage !== stage) throw Error("Unexpected stage " + index);
  const start = entry.elapsed_ms;
  const end = events[index+1]?.elapsed_ms ?? Infinity;
  const segment = rows.filter(r => r[0] >= start && r[0] < end);
  if (segment.length < 4) throw Error("Insufficient samples for stage " + index);
  const from = segment[0][axis], to = segment[segment.length-1][axis];
  const begin = segment.findIndex(r => Math.abs(r[axis] - from) > 0.001) - 1;
  if (begin < 0 || Math.abs(to-from) < (axis<=2 ? 50 : .95) || (to>from) !== opening ||
      Math.min(from, to) !== 0) {
    throw Error("Invalid range for stage " + index + ". Check the viewport and motion preference.");
  }
  // The start of a spring is the first layout that sets the target. It can
  // be later than the UI event. Retain the final resting sample as well.
  const t0 = segment[begin][0];
  const tail = segment.findIndex(r => r[0] >= t0 + duration);
  if (tail <= begin) throw Error("No settled frame for stage " + index);
  const samples = segment.slice(begin,tail+1);
  const ref = spring({duration,bounce:0.1,keyframes:[0,1]});
  let worst = 0;
  const gaps = [];
  const coordinates = new Set();
  for (const [i,row] of samples.entries()) {
    const time = row[0]-t0;
    if (i) gaps.push(row[0]-samples[i-1][0]);
    const amount = time >= duration ? 1 : axis===3 ? enter(time/duration) :
      axis===4 ? composer(time/duration) : Math.min(1,Math.max(0,ref.next(time).value));
    const predicted = from + (to-from)*amount;
    worst = Math.max(worst,Math.abs(predicted-row[axis]));
    coordinates.add(row[axis]);
  }
  return {
    index, stage, component: ["","sidebar","panel","menu","composer"][axis], duration_ms: duration,
    layout_start_ms:t0, from, to, layouts:samples.length, positions:coordinates.size,
    median_gap_ms:round(quantile(gaps, 0.5)), longest_gap_ms:round(Math.max(...gaps)),
    max_position_error:round(worst,100000), passed: worst <= (axis<=2 ? 0.05 : 0.0002) && coordinates.size >= 4,
  };
});
const result = {
  units: "logical pixels for the panel and sidebar, normalized values for the menu and composer", clock: "monotonic time since the tour started",
  source: "GPUI layouts, before presentation to the screen",
  layout_count:rows.length, matched:results.filter(v=>v.passed).length,
  cases:results, passed:results.every(v=>v.passed)
};
console.log(JSON.stringify(result,null,2));
if (!result.passed) process.exitCode=1;
