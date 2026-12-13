// Pure reference for physical pixel positions. No production app JS is loaded.
const {spring}=require("../../../work/timing/node_modules/motion-dom");
const fps=Number(process.argv[2]), scale=Number(process.argv[3]);
if(!Number.isInteger(fps)||fps<=0||fps>1000||!(scale>0)) process.exit(2);
const stops=[0,.086,.2539,.428,.5786,.698,.7879,.8534,.8998,.9323,.9546,.9697,.98,.9868,.9913,.9943,.9963,.9976,.9985,1];
const sample=t=>{const x=Math.min(1,t/200)*19; const i=Math.min(18,Math.floor(x));return stops[i]*(1-x+i)+stops[i+1]*(x-i)};
function oscillator(duration){const ref=spring({duration,bounce:.1,keyframes:[0,1]});return t=>Math.min(1,Math.max(0,ref.next(t).value));}
const side=oscillator(300),panel=oscillator(350);
const spin=spring({duration:550,bounce:.15,keyframes:[0,1]});
for(let i=0;i<=Math.ceil(11*fps/10);i++){
 const t=i*1000/fps;
 const progress=spin.next(t).value;
 const decay=t<550?0:spin.next(t-550).value;
 const angle=-Math.PI*2*progress;
 const radius=28*(1+.18*(progress-decay));
 const values=[405*side(t),649*panel(t),320*sample(t),40+radius*Math.cos(angle),40+radius*Math.sin(angle)];
 console.log(values.map(x=>Math.round(scale*x)).join(" "));
}
