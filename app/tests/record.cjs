// Optional, offline once motion-dom 15.0.2 is installed into work/timing.
// Records pure function outputs. No app archive or account is needed.
const {spring}=require("../../work/timing/node_modules/motion-dom");
const {writeFileSync}=require("node:fs");
const {join}=require("node:path");
const out=[];
const clamp=x=>Math.min(1,Math.max(x,0));
const stops=[0,.086,.2539,.428,.5786,.698,.7879,.8534,.8998,.9323,.9546,.9697,.98,.9868,.9913,.9943,.9963,.9976,.9985,1];
function composer(t){
  const x=clamp(t)*19;
  const i=Math.min(18,Math.floor(x));
  return stops[i]*(1-(x-i))+stops[i+1]*(x-i);
}
function menu(t){
  if(t<=0||t>=1)return clamp(t);
  // Newton's method for the entry Bezier.
  let u=t;
  for(let i=0;i<12;i++){
    const x=.91*u*u*u-.48*u*u+.57*u;
    u=clamp(u-(x-t)/(2.73*u*u-.96*u+.57));
  }
  return 1-(1-u)**3;
}
function meter(t,fn){
  const x1=fn==="drain"?.4:fn==="context"?0:.2, x2=fn==="context"?.58:.2;
  const a=3*x1-3*x2+1,b=3*x2-6*x1,c=3*x1;
  if(t<=0 || t>=1) return clamp(t);
  let u=clamp(t);
  for(let i=0;i<10;i++)u=clamp(u-(((a*u+b)*u+c)*u-clamp(t))/((3*a*u+2*b)*u+c));
  return u*u*(3-2*u);
}
for (let [fn,duration] of [["sidebar",300],["panel",350],["composer",200],["menu",150],["spin",550],["meter",400],["drain",280],["context",120]]){
  const oscillator=spring({duration,bounce:fn==="spin"?.15:.1,keyframes:[0,1]});
  const points=Array.from({length:81},(_,i)=>i*duration/80);
  points.push(1,8.33,16.667,33.333,66.667,111,142,213,499);
  for (const t of [...new Set(points)].sort((a,b)=>a-b)){
    const expected=["meter","drain","context"].includes(fn)?meter(t/duration,fn):fn==="composer"?composer(t/duration):fn==="menu"?menu(t/duration):fn==="spin"?oscillator.next(t).value:clamp(oscillator.next(t).value);
    out.push(JSON.stringify({fn,args:[t],expected}));
  }
}
writeFileSync(join(__dirname,"motion.jsonl"),out.join("\n")+"\n");
console.log(out.length,"recorded samples");
