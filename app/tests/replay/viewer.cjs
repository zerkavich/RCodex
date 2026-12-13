// Regenerate the self-contained comparison after a successful tour.
const fs = require("node:fs"), path = require("node:path");
const root = path.resolve(__dirname, "../../..");
const dir = path.join(root, "Screenshots"), checks = path.join(dir, "Checks");
const read = file => fs.readFileSync(file, "utf8").replace(/^\uFEFF/, "");
const input = read(path.join(__dirname, "../motion.jsonl")).trim().split(/\r?\n/).map(s=>JSON.parse(s));
const durations={sidebar:300,panel:350,composer:200,menu:150,spin:550};
const curves={},actual={};
for(const [key,limit] of Object.entries(durations)){
  const samples=input.filter(s=>s.fn===key&&s.args[0]<=limit);
  curves[key]=samples.map(s=>[s.args[0], +s.expected.toFixed(7)]).sort((a,b)=>a[0]-b[0]);
  if(!curves[key].length || curves[key].at(-1)[0]!==limit || curves[key][0][0]!==0) {
    throw Error("Reference interval is incomplete.");
  }
}
if (!process.argv.includes("--reference-only")){
  const report=JSON.parse(read(path.join(checks,"layout.json")));
  const csv=read(path.join(checks,"layouts.csv")).trim().split(/\r?\n/).slice(1).map(s=>s.split(",").map(Number));
  if(!report.passed||report.layout_count!==csv.length || !csv.every(row=>row.every(Number.isFinite))){
    throw Error("Position report does not match the tour data.");
  }
  for(const [key,index,axis] of [["panel",19,2],["sidebar",5,1],["composer",16,4],["menu",11,3]]){
    const entry=report.cases.find(r=>r.index===index);
    if(entry?.component!==key||!entry.passed ||entry.duration_ms!==durations[key]) throw Error("Incomplete component measurement.");
    const start=csv.findIndex(row=>row[0]===entry.layout_start_ms);
    const rows=csv.slice(start,start+entry.layouts);
    if(start<0||rows.length!==entry.layouts||rows.at(-1)[0]<entry.layout_start_ms+entry.duration_ms)throw Error("Missing frames.");
    const values=rows.map(row=>[+(row[0]-entry.layout_start_ms).toFixed(3),+((row[axis]-entry.from)/(entry.to-entry.from)).toFixed(6)]);
    actual[key]={values,median:Number(entry.median_gap_ms)};
  }
}
const html=read(path.join(__dirname,"viewer.html")).replace("__DATA__",JSON.stringify({curves,actual}));
fs.mkdirSync(dir,{recursive:true});
fs.writeFileSync(path.join(dir,"Motion.html"),html);
console.log("Motion preview built with "+Object.keys(actual).length+" measured transitions.");
