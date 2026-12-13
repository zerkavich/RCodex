// Read-only image measurements. No original account screenshot is packaged.
// Run from any folder with Node and ffmpeg on PATH. Use --gallery to regenerate
// the offline viewer from the local sample screenshot in Screenshots.
"use strict";
const fs=require("node:fs"),path=require("node:path"),{execFileSync}=require("node:child_process");
const [args,extra]=process.argv.slice(2);
const base=path.resolve(__dirname,"../../.."), gallery=path.join(base,"Screenshots");
const baseline=require("./bounds.json"), exportView=args==="--gallery";
if(extra || (args && args.startsWith("--") && !exportView)) throw Error("Pass a single capture PNG or --gallery.");
const input=!args || exportView ? path.join(gallery,"Split view.png") : path.resolve(args);
const [w,h]=baseline.viewport;
const file=fs.readFileSync(input);
if (file.length<33 || !file.subarray(0,8).equals(Buffer.from("89504e470d0a1a0a","hex")) ||
    file.readUInt32BE(16)!==w || file.readUInt32BE(20)!==h) {
  throw Error("The test needs a "+w+" × "+h+" client-area PNG.");
}
const rgb=execFileSync("ffmpeg.exe",["-hide_banner","-v","error","-f","image2pipe","-c:v","png","-i","pipe:0","-frames:v","1","-f","rawvideo","-pix_fmt","rgb24","pipe:1"],
  {input:file,maxBuffer:w*h*4,windowsHide:true});
if (rgb.length!==w*h*3) throw Error("Decoded image size changed.");
const regions=baseline.regions.map(r=>{
  const {area:[x0,y0,x1,y1],channel,threshold}=r;
  if(x0<0||y0<0||x1>w||y1>h||x0>=x1||y0>=y1) throw Error("Invalid search bounds.");
  let client=[w,h,-1,-1];
  for(let y=y0;y<y1;y++)for(let x=x0;x<x1;x++){
    const p=3*(x+y*w), g=rgb[p+1];
    const v=channel==="red" ? rgb[p] : channel==="green contrast" ? Math.min(g-rgb[p],g-rgb[p+2]+4) : g;
    if(v<threshold) continue;
    client[0]=Math.min(client[0],x);client[1]=Math.min(client[1],y);
    client[2]=Math.max(client[2],x);client[3]=Math.max(client[3],y);
  }
  if(client[2]===-1) throw Error("No matching pixels in "+r.name);
  const delta=client.map((n,i)=>Math.abs(n-r.reference[i]));
  return {...r,client,largest_edge_difference:Math.max(...delta)};
});
const report={...baseline,regions,matched:regions.filter(r=>!r.largest_edge_difference).length};
const json=JSON.stringify(report,null,2)+"\n";
if(exportView) {
  const content=fs.readFileSync(path.join(__dirname,"alignment.html"),"utf8");
  const data=JSON.stringify(report).replace(/</g,"\\u003c");
  fs.mkdirSync(path.join(gallery,"Checks"),{recursive:true});
  fs.writeFileSync(path.join(gallery,"Checks/regions.json"),json);
  fs.writeFileSync(path.join(gallery,"Alignment.html"),content.replace("__DATA__",()=>data));
  console.log("Wrote alignment viewer. Matched "+report.matched+" of "+regions.length+" measured bounds.");
} else process.stdout.write(json);
if(report.matched!==regions.length) process.exitCode=1;
