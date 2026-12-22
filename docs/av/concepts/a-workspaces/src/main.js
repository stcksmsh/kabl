const W0=1440,H0=900,A=APPS.graphite,acc=ACC.amber,F=faceStyle('hybrid',A,acc),SG=A.sig,GOOD='#5CCB8A',STRIP=64,SB=26,TB=48;
FACES={
 seq:{title:'Sequencer',short:'Seq',fam:'timing',w:660,send:1,body:'seq',ins:[['Clock','gate'],['Reset','gate']],outs:[['Gate','gate'],['Pitch','pitch'],['Vel','cv']]},
 va:{title:'VA Oscillator',short:'VA Osc',fam:'osc',w:240,more:7,well:'saw',rows:[[{l:'Frequency',val:'262 Hz',v:.56,size:24},{l:'Fine',val:'+0 ct',v:.5,size:16},{l:'Pulse width',val:'50 %',v:.5,size:16}],{seg:['SIN','TRI','SAW','SQR'],sel:2}],ins:[['Pitch','pitch'],['Sync','gate']],outs:[['Out','audio'],['Stereo','audio',2]]},
 svf:{title:'SVF Filter',short:'SVF',fam:'filter',w:210,well:'svf',rows:[[{l:'Cutoff',val:'1.00 kHz',v:.52,size:24,mod:[.76,.64]},{l:'Resonance',val:'0.30',v:.32,size:24}]],ins:[['In','audio'],['Cut CV','cv'],['Res CV','cv']],outs:[['LP','audio'],['BP','audio'],['HP','audio'],['Notch','audio']]},
 adsr:{title:'ADSR',short:'ADSR',fam:'env',w:240,send:1,well:'adsr',hseg:['CONT','KEY'],rows:[[{l:'Attack',val:'10 ms',v:.2},{l:'Decay',val:'180 ms',v:.42},{l:'Sustain',val:'0.62',v:.62},{l:'Release',val:'420 ms',v:.5}]],ins:[['Gate','gate']],outs:[['Out','cv']]},
 vca:{title:'VCA',short:'VCA',fam:'amp',w:210,rows:[[{l:'Gain',val:'1.00',v:.8,size:24}],{seg:['LIN','EXP'],sel:0}],ins:[['In','audio'],['CV','cv']],outs:[['Out','audio']]},
 out:{title:'Output',short:'Out',fam:'amp',w:210,well:'stereo',rows:[[{l:'Level',val:'−6.0 dB',v:.72,size:24}]],ins:[['In','audio',2]],outs:[]}
};
PATCH=[['seq','Pitch','va','Pitch','pitch'],['seq','Gate','adsr','Gate','gate'],['va','Out','svf','In','audio'],['svf','LP','vca','In','audio'],['adsr','Out','vca','CV','cv'],['vca','Out','out','In','audio']];
const ROWS=[['seq','va','svf'],['adsr','vca','out']];
IC.jump='M6 3.5H3.5V12.5H12.5V10M9 3.5H12.5V7M12.5 3.5L7.5 8.5';IC.screen='M2.5 3.5H13.5V11H2.5ZM6 13.5H10';IC.back='M2.5 3.5H13.5V12.5H2.5ZM5 6H8V8.5H5Z';IC.x='M4 4L12 12M12 4L4 12';
const R=(x,y,w,h,o={})=>`<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${o.r??0}" fill="${o.fill||'none'}"${o.st?` stroke="${o.st}" stroke-width="${o.sw||1}"`:''}${o.d?` stroke-dasharray="${o.d}"`:''}${o.op!=null?` opacity="${o.op}"`:''}/>`;
const lab=(s,x,y,o={})=>T(s,x,y,{f:COND,size:12,w:600,fill:A.tx2,ls:.08,...o});
const mono=(s,x,y,o={})=>T(s,x,y,{f:MONO,size:11,fill:A.tx2,...o});
const keycap=(k,x,y)=>{const w=Math.max(18,tw(k,10.5,500,MONO)+10);return{w,svg:R(x,y,w,18,{r:4,fill:A.inset,st:A.line2})+T(k,x+w/2,y+13,{f:MONO,size:10.5,w:500,fill:A.tx2,a:'middle'})}};
/* socket glyphs: shape = how it behaves, colour = what it carries */
const COL={value:SG.cv,event:SG.gate,sound:SG.audio,picture:VID};
function sock(k,x,y,on=true,s=1,c=COL[k]){const h=on?c:A.rack,st=`stroke="${c}" stroke-width="${2}"`;
  if(k==='value')return`<circle cx="${x}" cy="${y}" r="${5.5*s}" fill="${h}" ${st}/>`;
  if(k==='event'){const r=7.5*s;return`<path d="M${x},${y-r}L${x+r},${y}L${x},${y+r}L${x-r},${y}Z" fill="${h}" ${st} stroke-linejoin="round"/>`}
  if(k==='sound')return`<rect x="${x-3.5*s}" y="${y-7.5*s}" width="${7*s}" height="${15*s}" rx="${3.5*s}" fill="${h}" ${st}/>`;
  return`<rect x="${x-5.5*s}" y="${y-5.5*s}" width="${11*s}" height="${11*s}" rx="1.5" fill="${h}" ${st}/>`}
function wire(k,a,b,o={}){const dx=Math.max(26,Math.abs(b.x-a.x)*.5),d=`M${a.x},${a.y}C${a.x+dx},${a.y} ${b.x-dx},${b.y} ${b.x},${b.y}`,c=COL[k],p=(w,col,x='')=>`<path d="${d}" fill="none" stroke="${col}" stroke-width="${w}" stroke-linecap="round" ${x}/>`;
  if(o.ghost)return p(2.4,c,'stroke-dasharray="6 6"');
  if(k==='picture')return p(13,c,'stroke-opacity=".12"')+p(6.5,c)+p(2.2,A.rack);
  if(k==='event')return p(9,c,'stroke-opacity=".12"')+p(1.2,c,'stroke-opacity=".6"')+p(5,c,'stroke-dasharray="0.1 13"');
  if(k==='sound')return p(4.6,c);
  return p(9,c,'stroke-opacity=".14"')+p(2.4,c)}
/* ---------- picture ---------- */
const hash=(x,y)=>{let h=Math.imul(x,374761393)+Math.imul(y,668265263);h=Math.imul(h^(h>>>13),1274126177);return((h^(h>>>16))>>>0)/4294967295};
const vn=(x,y)=>{const i=Math.floor(x),j=Math.floor(y),f=x-i,g=y-j,u=f*f*(3-2*f),v=g*g*(3-2*g);return (hash(i,j)*(1-u)+hash(i+1,j)*u)*(1-v)+(hash(i,j+1)*(1-u)+hash(i+1,j+1)*u)*v};
const fbm=(x,y)=>{let s=0,a=.5;for(let i=0;i<5;i++){s+=a*vn(x,y);x=x*2+17;y=y*2+9;a*=.5}return s};
const PAL=[[7,8,18],[30,28,84],[32,112,140],[96,196,178],[255,206,140]];
const pal=t=>{t=Math.max(0,Math.min(.999,t))*4;const i=Math.floor(t),f=t-i;return PAL[i].map((v,k)=>v+(PAL[i+1][k]-v)*f)};
function cv(w,h){const c=document.createElement('canvas');c.width=w;c.height=h;return c}
function art(w,h,o){const c=cv(w,h),x=c.getContext('2d'),im=x.createImageData(w,h),sc=o.scale||3.2,RR=[[.17,1],[.36,.7],[.62,.36]];
  for(let j=0;j<h;j++)for(let i=0;i<w;i++){const u=(i-w/2)/h,v=(j-h/2)/h;let r=0,g=0,b=0;
    if(o.field){const q=fbm(u*sc+3,v*sc+8),p=fbm(u*sc+2.6*q+1,v*sc+3.1*q+5),n=Math.pow(Math.max(0,(p-.28)*1.9),1.35)*(o.bright??.85);[r,g,b]=pal(n*(1-.35*(u*u+v*v)))}
    if(o.ring){const d=Math.hypot(u,v);for(const[rr,a]of RR){const e=Math.abs(d-rr),k=a*(Math.exp(-((e/.008)**2))+.34*Math.exp(-e/.028));r+=255*k;g+=150*k;b+=176*k}}
    const p=(j*w+i)*4;im.data[p]=r;im.data[p+1]=g;im.data[p+2]=b;im.data[p+3]=255}
  x.putImageData(im,0,0);
  if(o.fb){const d=cv(w,h),y=d.getContext('2d');y.drawImage(c,0,0);y.globalCompositeOperation='lighten';for(let k=1;k<16;k++){const s=1+.022*k;y.globalAlpha=.78*Math.pow(.86,k);y.setTransform(1,0,0,1,w/2,h/2);y.rotate(.012*k);y.scale(s,s);y.drawImage(c,-w/2,-h/2)}return d.toDataURL('image/jpeg',.88)}
  return c.toDataURL('image/jpeg',.88)}
let ART=null;const arts=()=>ART||(ART={field:art(336,190,{field:1}),dim:art(336,190,{field:1,bright:.3}),ring:art(336,190,{ring:1}),comp:art(336,190,{field:1,ring:1}),fb:art(336,190,{field:1,ring:1,fb:1}),big:art(880,496,{field:1,ring:1,fb:1}),compd:art(336,190,{field:1,ring:1,bright:.3}),fbd:art(336,190,{field:1,ring:1,fb:1,bright:.3}),bigd:art(880,496,{field:1,ring:1,fb:1,bright:.3})});
const img=(k,x,y,w,h,r=4)=>{const id='c'+(img.n=(img.n||0)+1);return`<clipPath id="${id}"><rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}"/></clipPath><image href="${arts()[k]}" x="${x}" y="${y}" width="${w}" height="${h}" preserveAspectRatio="xMidYMid slice" clip-path="url(#${id})"/>`+R(x+.5,y+.5,w-1,h-1,{r,st:'rgba(255,255,255,.12)'})};
/* ---------- chrome ---------- */
function knobS(cx,cy,r,v,o={}){const a0=-225*Math.PI/180,sw=270*Math.PI/180,ar=r+(o.g||4),pt=(a,q)=>[cx+Math.cos(a)*q,cy+Math.sin(a)*q],arc=t=>{const[x0,y0]=pt(a0,ar),[x1,y1]=pt(a0+sw*t,ar);return`M${x0},${y0}A${ar},${ar} 0 ${sw*t>Math.PI?1:0} 1 ${x1},${y1}`},[p,q]=pt(a0+sw*v,r*.3),[s,t]=pt(a0+sw*v,r*.78),lw=o.lw||2.5;
  return`<path d="${arc(1)}" stroke="${A.line2}" stroke-width="${lw}" fill="none" stroke-linecap="round"/><path d="${arc(v)}" stroke="${acc.c}" stroke-width="${lw}" fill="none" stroke-linecap="round"/><circle cx="${cx}" cy="${cy}" r="${r}" fill="${F.skirt}" stroke="rgba(255,255,255,.1)"/><circle cx="${cx}" cy="${cy}" r="${r*.8}" fill="url(#cap-hyb-d)"/><line x1="${p}" y1="${q}" x2="${s}" y2="${t}" stroke="${A.tx}" stroke-width="${o.pw||2}" stroke-linecap="round"/>`}
const TABS={};
function chrome(W,H,screen,o={}){let s=R(0,0,W,H,{fill:A.bg})+R(0,0,W,TB,{fill:A.bar})+R(0,TB-1,W,1,{fill:A.line});const P=t=>s+=t;
  P(R(16,12,24,24,{r:6,fill:acc.c})+`<path d="M22,18.5C28,18.5 28,29.5 34,29.5" stroke="${acc.ink}" stroke-width="2.2" fill="none" stroke-linecap="round"/><circle cx="21.5" cy="18.5" r="2.4" fill="${acc.ink}"/><circle cx="34.5" cy="29.5" r="2.4" fill="${acc.ink}"/>`+T('kabl',48,30,{size:17,w:600,fill:A.tx}));
  P(R(100,10,200,28,{r:6,fill:A.surf,st:A.line})+T('PIECE',110,28,{f:MONO,size:10,w:500,fill:A.tx3,ls:.06})+T('Ring Study',152,28.5,{size:13,w:500,fill:A.tx})+icon('chev',276,16,A.tx2));
  const vs=['Rack','Video','Perform','Sounds'],vw=80,vx=Math.round(W/2-vw*2);P(R(vx,10,vw*4,28,{r:7,fill:A.inset}));
  vs.forEach((v,i)=>{const on=v.toLowerCase()===screen,x=vx+i*vw,mx=x+vw/2+(i===1?6:0);TABS[v]={x:x+vw/2,y:38};if(on)P(R(x+2,12,vw-4,24,{r:5,fill:A.raised,st:o.spring&&i===1?SG.cv:A.line,sw:o.spring&&i===1?2:1}));
    if(i===1)P(R(mx-tw(v,13,600)/2-15,20,8,8,{r:1.5,fill:VID}));P(T(v,mx,28.5,{size:13,w:on?600:500,fill:on?A.tx:A.tx2,a:'middle'}))});
  if(screen==='rack'||screen==='video'){const k=keycap('V',vx-26,15);P(k.svg)}
  let rx=W-16;const bt=(l,p)=>{const bw=tw(l,13,600)+28;rx-=bw;P(R(rx,10,bw,28,{r:6,fill:p?acc.c:A.surf,st:p?null:A.line})+T(l,rx+bw/2,28.5,{size:13,w:600,fill:p?acc.ink:A.tx,a:'middle'}));rx-=8},ib=n=>{rx-=28;P(icon(n,rx+6,16,A.tx2));rx-=4};
  bt('Save',true);
  if(screen==='rack'||screen==='video'){ib('plus');const z=o.zoom||'100 %';rx-=tw(z,12,500,MONO)+4;P(T(z,rx+2,28.5,{f:MONO,size:12,w:500,fill:A.tx}));ib('minus');ib('fit')}
  ib('redo');ib('undo');
  if(screen!=='perform'){const fw=154;rx-=fw;P(R(rx,10,fw,28,{r:6,fill:A.surf,st:A.line})+icon('search',rx+9,16,A.tx3)+T(screen==='video'?'Add node':'Add module',rx+32,28.5,{size:13,fill:A.tx3})+keycap('A',rx+fw-25,15).svg)}
  const sy=H-SB;P(R(0,sy,W,SB,{fill:A.bar})+R(0,sy,W,1,{fill:A.line}));
  for(let c=0;c<2;c++)P(R(16,sy+8+c*6,80,4,{r:2,fill:A.inset})+R(16,sy+8+c*6,[56,52][c],4,{r:2,fill:GOOD}));
  let x=110;for(const t of ['−9.4 dB','48 kHz · 128','CPU 6 %',...(o.status||[])]){P(mono(t,x,sy+17));x+=tw(t,11,400,MONO)+22}
  if(o.hint){let hx=W-16;for(const[k,t]of[...o.hint].reverse()){hx-=tw(t,12,400);P(T(t,hx,sy+17.5,{size:12,fill:A.tx2}));const w=Math.max(18,tw(k,10.5,500,MONO)+10);hx-=w+6;P(keycap(k,hx,sy+4).svg);hx-=16}}
  return s}
/* the strip: identical pixels in Rack and Video */
function strip(W,H,bloom=.5){const y=H-SB-STRIP;let s=R(0,y,W,STRIP,{fill:A.surf})+R(0,y,W,1,{fill:A.line});const c=y+32;
  s+=`<circle cx="36" cy="${c}" r="18" fill="${acc.c}"/>`+icon('stop',28,c-8,acc.ink,1,1.2);
  s+=T('124.0',68,c+2,{size:20,w:600,fill:A.tx})+mono('BPM',68+tw('124.0',20,600)+7,c+2,{fill:A.tx3})+mono('17 . 3 . 2',68,c+19,{size:11.5,fill:A.tx2});
  for(let i=0;i<4;i++)s+=R(151+i*13,c+11,8,8,{r:2,fill:i===2?acc.c:A.inset});
  s+=R(214,y+12,1,40,{fill:A.line})+lab('MACROS',230,c+4);
  s+=knobS(316,c,15,bloom)+T('Bloom',346,c-4,{size:14,w:600,fill:A.tx})+mono(bloom.toFixed(2),346+tw('Bloom',14,600)+10,c-4,{size:11.5});
  s+=T('SVF Cutoff',346,c+15,{size:12,fill:A.tx2});let x=346+tw('SVF Cutoff',12)+12;s+=R(x,c+6.5,8,8,{r:1.5,fill:VID})+T('Field Scale',x+13,c+15,{size:12,fill:A.tx2});
  s+=R(518,c-14,82,28,{r:7,st:A.line})+T('+ Macro',559,c+4.5,{size:12.5,w:500,fill:A.tx2,a:'middle'});
  s+=R(620,y+12,1,40,{fill:A.line})+lab('CUES',636,c+4);
  ['Intro','Build','Drop','Outro'].forEach((n,i)=>{const px=684+i*106,on=i===2,q=i===3;s+=R(px,c-17,98,34,{r:8,fill:on?acc.c:A.raised,st:on?acc.c:A.line})+T(n,px+12,c+5,{size:13,w:600,fill:on?acc.ink:A.tx})+mono(String(i+1),px+86,c+4.5,{a:'end',fill:on?acc.ink:A.tx3})});
  s+=R(1108,c-17,68,34,{r:8,st:A.line})+T('+ Cue',1142,c+4.5,{size:12.5,w:500,fill:A.tx2,a:'middle'});
  s+=mono('Launch: next bar',W-16,c+4,{a:'end'});return s}
const arrow=(x,y)=>T('→',x,y,{size:12.5,fill:A.tx3,a:'middle'});
function tabsRow(dx,y,w,ts){let s='',x=dx+16;ts.forEach((t,i)=>{s+=T(t,x,y+27,{size:13,w:i?500:600,fill:i?A.tx2:A.tx});if(!i)s+=R(x,y+37,tw(t,13,600),2,{r:1,fill:acc.c});x+=tw(t,13,600)+20});return s+R(dx,y+39,w,1,{fill:A.line})}
/* ---------- 1 rack ---------- */
function rack(){const W=W0,H=H0,D=320,cw=W-D,top=TB,bot=H-SB-STRIP,z=.95;let o=chrome(W,H,'rack',{zoom:'95 %',status:['Voices 4 / 8'],hint:[['V','see ADSR in Video']]});
  o+=R(0,top,cw,bot-top,{fill:A.rack});const J={};let faces='';const rh=12,rowH=(FACE_H+2*rh)*z,Y=[];
  ROWS.forEach((row,ri)=>{const y=top+14+ri*(rowH+12);Y.push(y);for(const ry of[y,y+(rh+FACE_H)*z]){o+=R(0,ry,cw,rh*z,{fill:A.rail});for(let h=18;h<cw;h+=26)o+=R(h-2.5,ry+rh*z/2-1.5,5,3,{r:1.5,fill:A.hole})}
    let x=20;row.forEach(id=>{faces+=drawFace(id,x,y+rh*z,z,A,F,acc,J);FACES[id].X=x;x+=(FACES[id].w+4)*z});if(ri===1){const w=150;faces+=R(x+24,y+rh*z+FACE_H*z/2-17,w,34,{r:8,st:A.line2,d:'4 4'})+T('+ Add module',x+24+w/2,y+rh*z+FACE_H*z/2+4.5,{size:13,w:500,fill:A.tx2,a:'middle'})}});
  o+=faces;o+=R(FACES.adsr.X-1,Y[1]+rh*z-1,FACES.adsr.w*z+2,FACE_H*z+2,{r:5,st:acc.c,sw:1.6});
  o+=cables(J,A,F)+HALO.join('');
  const a=J['adsr:Out'];o+=R(a.x+9,a.y-15,8,8,{r:1.5,fill:VID,st:A.rack,sw:1.5});
  const dx=cw;o+=R(dx,top,D,bot-top,{fill:A.bar})+R(dx,top,1,bot-top,{fill:A.line})+tabsRow(dx,top,D,['Routing','Explain','Inspect']);
  let y=top+68;const nm={seq:'Seq',va:'VA Osc',svf:'SVF',adsr:'ADSR',vca:'VCA',out:'Output'};
  o+=lab('CABLES',dx+16,y)+mono('6',W-16,y,{a:'end',fill:A.tx3});y+=12;
  PATCH.forEach(([a,b,c,d,t],i)=>{const yy=y+i*32;o+=mono(String(i+1).padStart(2,'0'),dx+18,yy+19,{fill:A.tx3})+R(dx+42,yy+13,16,4,{r:2,fill:SG[t]})+T(`${nm[a]} ${b}`,dx+68,yy+19.5,{size:12.5,w:500,fill:A.tx})+arrow(dx+170,yy+19.5)+T(`${nm[c]} ${d}`,dx+188,yy+19.5,{size:12.5,w:500,fill:A.tx})});
  y+=6*32+26;o+=lab('MODULATION',dx+16,y)+mono('2',W-16,y,{a:'end',fill:A.tx3});y+=12;
  [['SVF Cutoff','+40 %',.4,0],['Field Scale','+50 %',.5,1]].forEach(([d,t,v,vid],i)=>{const yy=y+i*32;o+=R(dx+16,yy+5,52,20,{r:10,fill:A.inset})+T('Bloom',dx+42,yy+19,{size:11.5,w:600,fill:A.tx,a:'middle'});if(vid)o+=R(dx+80,yy+11,8,8,{r:1.5,fill:VID});o+=T(d,dx+(vid?94:80),yy+19.5,{size:12.5,w:500,fill:A.tx})+R(W-100,yy+13,40,4,{r:2,fill:A.inset})+R(W-100,yy+13,40*v,4,{r:2,fill:SG.cv})+mono(t,W-16,yy+19,{a:'end'})});
  y+=2*32+26;o+=R(dx+16,y-9,9,9,{r:1.5,fill:VID})+lab('TO VIDEO',dx+31,y)+mono('2',W-16,y,{a:'end',fill:A.tx3});y+=12;
  [['value','ADSR Level','Field Brightness',1],['event','Sequencer Step','Ring Spawn',0]].forEach(([k,a,b,sel],i)=>{const yy=y+i*36;if(sel)o+=R(dx+8,yy,D-16,32,{r:6,fill:A.raised,st:A.line});o+=sock(k,dx+25,yy+16,true,.85)+T(a,dx+42,yy+20.5,{size:12.5,w:500,fill:A.tx})+arrow(dx+146,yy+20.5)+T(b,dx+162,yy+20.5,{size:12.5,w:500,fill:A.tx})+icon('jump',W-34,yy+9,A.tx2,.9)});
  y+=2*36+14;o+=R(dx+16,y,D-32,84,{r:8,fill:A.surf,st:A.line})+T('ADSR',dx+30,y+25,{size:13,w:600,fill:A.tx})+T('Shapes the loudness of every note. Its level',dx+30,y+46,{size:12.5,fill:A.tx2})+T('also brightens the noise field in Video.',dx+30,y+65,{size:12.5,fill:A.tx2});
  return o+strip(W,H)}
/* ---------- 2 video ---------- */
const VC=1020;
function node(S,id,x,y,w,o){let s=R(x+1,y+4,w,o.h,{r:7,fill:'rgba(0,0,0,.5)'})+R(x,y,w,o.h,{r:7,fill:A.surf,st:o.sel?acc.c:A.line2,sw:o.sel?1.8:1});
  s+=T(o.title.toUpperCase(),x+12,y+19,{f:COND,size:12.5,w:600,fill:o.col,ls:.07});let cy=y+30;
  if(o.thumb){const tw2=w-16,th=Math.round(tw2*9/16);s+=img(o.thumb,x+8,cy,tw2,th);cy+=th+4}
  if(o.out){const c=cy+12;s+=T('Picture',x+w-14,c+4,{size:12,fill:A.tx2,a:'end'});S[id+'.out']={x:x+w,y:c,k:'picture',on:true};cy+=26}
  for(const p of o.rows||[]){const c=cy+13;
    if(p.k)S[id+'.'+p.l]={x,y:c,k:p.k,on:!!p.on};
    if(p.v==null)s+=T(p.l,x+14,c+4,{size:12,fill:p.on?A.tx:A.tx2})+(p.val?mono(p.val,x+w-12,c+4,{a:'end'}):'');
    else{const fx=x+13,fw=w-23,ex=p.focus;s+=R(fx,c-12,fw,24,{r:5,fill:A.inset,st:ex?SG.cv:A.line,sw:ex?1.5:1});
      const bx=fx+8,bw=fw-16,by=c+6;s+=R(bx,by,bw,3,{r:1.5,fill:A.line2});
      if(p.mod)s+=R(bx+bw*p.v,by,bw*(p.mod-p.v),3,{fill:SG.cv,op:.6})+R(bx+bw*p.v-1,by-2,2.5,6,{fill:A.tx})+R(bx+bw*p.now-1.5,by-2,3,6,{fill:SG.cv});
      else s+=R(bx,by,bw*p.v,3,{r:1.5,fill:A.tx2});
      s+=T(p.l,fx+8,c+2.5,{size:12,w:500,fill:A.tx})+mono(p.val,fx+fw-8,c+2.5,{a:'end',fill:p.mod?SG.cv:A.tx2})}
    cy+=27}
  return s}
function srcNode(S,id,x,y,o){const w=166,h=96;let s=R(x+1,y+4,w,h,{r:7,fill:'rgba(0,0,0,.5)'})+R(x,y,w,h,{r:7,fill:A.surf,st:o.sel?acc.c:A.line2,sw:o.sel?1.8:1});let ix=x+12;
  if(o.rail){s+=`<path d="M${x+7},${y+.5}H${x+14}V${y+h-.5}H${x+7}A6.5,6.5 0 0 1 ${x+.5},${y+h-7}V${y+7}A6.5,6.5 0 0 1 ${x+7},${y+.5}Z" fill="#2A2C31"/>`;for(let i=0;i<4;i++)s+=R(x+5.5,y+13+i*21,4,8,{r:2,fill:A.hole});ix=x+24}
  s+=T(o.title.toUpperCase(),ix,y+20,{f:COND,size:12.5,w:600,fill:o.col,ls:.07});
  const vx=ix,vw=x+w-14-ix,vy=y+30,vh=34;
  if(o.trace==='env'){s+=R(vx,vy,vw,vh,{r:4,fill:A.inset,st:A.line});let d='';for(let i=0;i<=60;i++){const f=i/60*2.6%1,g=f<.08?f/.08:f<.7?.62+.38*Math.exp(-(f-.08)*9):.62*Math.exp(-(f-.7)*11);d+=(i?'L':'M')+(vx+4+i/60*(vw-8)).toFixed(1)+','+(vy+vh-5-g*(vh-10)).toFixed(1)}s+=`<path d="${d}" fill="none" stroke="${SG.cv}" stroke-width="1.8" stroke-linejoin="round"/>`}
  if(o.trace==='step'){const n=8,g=(vw+3)/n;for(let i=0;i<n;i++)s+=R(vx+i*g,vy+6,g-3,vh-12,{r:3,fill:i===4?SG.gate:A.inset,st:i===4?SG.gate:A.line})}
  if(o.trace==='macro'){s+=knobS(vx+17,vy+18,13,.5)+T('0.50',vx+42,vy+23,{f:MONO,size:13,w:500,fill:A.tx})}
  s+=mono(o.from,ix,y+h-12,{size:10.5});if(o.rail)s+=icon('jump',x+w-28,y+h-23,A.tx2,.85);
  S[id+'.out']={x:x+w,y:y+47,k:o.k,on:true};return s}
function pointer(x,y){return`<path d="M${x},${y}l0,19l4.6,-4.2l3,7l3.4,-1.5l-3,-6.8l6.2,-.4Z" fill="#fff" stroke="#000" stroke-width="1.2" stroke-linejoin="round"/>`}
function video(mode){const W=W0,H=H0,top=TB,bot=H-SB-STRIP,pick=mode==='pick',carry=mode==='carry',linked=mode==='base',pan=pick?156:0,S={},env=FAM.env;
  let o=chrome(W,H,'video',{spring:carry,hint:carry?[['Esc','put the cable back']]:pick?[['↑ ↓','try a signal'],['Enter','link it'],['Esc','cancel']]:[['A','add node'],['M','mute node'],['B','picture behind'],['V','back to Rack']]});
  o+=R(0,top,VC,bot-top,{fill:A.rack})+`<clipPath id="cv"><rect x="0" y="${top}" width="${VC}" height="${bot-top}"/></clipPath><g clip-path="url(#cv)">`+R(0,top,VC,bot-top,{fill:'url(#dots)'});
  const L=c=>mix(FAM[c],'#FFFFFF',.15),PX=mix(VID,'#FFFFFF',.15);let n='';
  if(linked)n+=srcNode(S,'env',20,214,{title:'ADSR Level',col:L('env'),rail:1,trace:'env',from:'ADSR · Out',k:'value'});
  n+=srcNode(S,'mac',20+pan,456,{title:'Bloom',col:acc.c,trace:'macro',from:'Macro',k:'value'});
  n+=srcNode(S,'step',20+pan,578,{title:'Sequencer Step',col:L('timing'),rail:1,trace:'step',from:'Sequencer',k:'event'});
  n+=node(S,'field',240+pan,72,190,{h:274,title:'Noise Field',col:PX,sel:!carry,thumb:linked?'field':(pick?'field':'dim'),out:1,rows:[
    linked?{l:'Brightness',k:'value',on:1,v:.2,mod:.9,now:.64,val:'0.64'}:pick?{l:'Brightness',k:'value',on:1,v:.2,mod:.9,now:.64,val:'0.64',focus:1}:{l:'Brightness',k:'value',v:.2,val:'0.20',focus:1},
    {l:'Scale',k:'value',on:1,v:.3,mod:.8,now:.55,val:'0.55'},{l:'Speed',k:'value',v:.25,val:'0.25'},{l:'Detail',k:'value',v:.6,val:'0.60'}]});
  n+=node(S,'ring',240+pan,400,190,{h:274,title:'Ring',col:PX,thumb:'ring',out:1,rows:[{l:'Spawn',k:'event',on:1,val:'each step'},{l:'Speed',k:'value',v:.45,val:'0.45'},{l:'Thickness',k:'value',v:.12,val:'0.12'},{l:'Life',k:'value',v:.5,val:'2 beats'}]});
  n+=node(S,'comp',488+pan,226,150,{h:222,title:'Composite',col:PX,thumb:carry?'compd':'comp',out:1,rows:[{l:'A',k:'picture',on:1},{l:'B',k:'picture',on:1},{l:'Mix',k:'value',v:1,val:'1.00'}]});
  n+=node(S,'fb',686+pan,240,150,{h:222,title:'Feedback',col:PX,thumb:carry?'fbd':'fb',out:1,rows:[{l:'In',k:'picture',on:1},{l:'Amount',k:'value',v:.86,val:'0.86'},{l:'Zoom',k:'value',v:.3,val:'1.02'}]});
  n+=node(S,'vout',880+pan,256,122,{h:128,title:'Video Out',col:PX,thumb:carry?'fbd':'fb',rows:[{l:'In',k:'picture',on:1}]});
  const ln=(k,a,b,x)=>wire(k,S[a],S[b],x);let ws='';
  if(linked)ws+=ln('value','env.out','field.Brightness');
  ws+=ln('value','mac.out','field.Scale')+ln('event','step.out','ring.Spawn')+ln('picture','field.out','comp.A')+ln('picture','ring.out','comp.B')+ln('picture','comp.out','fb.In')+ln('picture','fb.out','vout.In');
  let sk='';for(const q of Object.values(S))sk+=sock(q.k,q.x,q.y,q.on);
  o+=`<g${carry?' opacity=".42"':''}>`+n+ws+sk+'</g>';
  const B=S['field.Brightness'];
  if(carry){for(const[k,q]of Object.entries(S))if(q.k==='value'&&!k.endsWith('.out')&&!q.on&&q!==B)o+=sock('value',q.x,q.y,false)+`<circle cx="${q.x}" cy="${q.y}" r="10" fill="none" stroke="${SG.cv}" stroke-width="1.5" stroke-opacity=".75"/>`;
    o+=R(240+13,B.y-12,190-23,24,{r:5,fill:A.inset,st:SG.cv,sw:1.8})+T('Brightness',262,B.y+4,{size:12,w:600,fill:A.tx})+mono('0.20',412,B.y+4,{a:'end',fill:A.tx})}
  o+='</g>';
  /* right panel */
  const dx=VC,D=W-VC;o+=R(dx,top,D,bot-top,{fill:A.bar})+R(dx,top,1,bot-top,{fill:A.line});
  o+=lab('PICTURE',dx+14,top+25)+R(W-198,top+8,122,26,{r:6,fill:A.surf,st:A.line})+T('This window',W-188,top+25.5,{size:12.5,w:500,fill:A.tx})+icon('chev',W-98,top+13,A.tx2)+icon('back',W-64,top+13,A.tx2)+icon('fit',W-34,top+13,A.tx2);
  if(pick)o+=R(dx+76,top+9,124,24,{r:12,fill:'rgba(56,198,178,.14)'})+T('Trying ADSR Level',dx+138,top+25,{size:12,w:500,fill:SG.cv,a:'middle'});
  o+=img(carry?'bigd':'big',dx+12,top+42,D-24,223,6);let y=top+42+223+8;
  o+=tabsRow(dx,y,D,['Node','Explain','Inspect']);y+=66;
  o+=T('Noise Field',dx+16,y,{size:15,w:600,fill:A.tx})+T('Slow clouds of light, made from noise.',dx+16,y+20,{size:12.5,fill:A.tx2});y+=48;
  o+=lab('MOVED BY SOUND',dx+16,y);y+=12;
  const card=(yy,name,src,k,base,mod,now,t,st)=>{let s=R(dx+12,yy,D-24,72,{r:8,fill:A.surf,st:st?SG.cv:A.line,d:st?'5 4':null})+T(name,dx+26,yy+23,{size:13,w:600,fill:A.tx});const w=tw(src,12,500)+34;s+=R(W-26-w,yy+8,w,22,{r:11,fill:A.inset})+sock(k,W-26-w+14,yy+19,true,.7)+T(src,W-26-w+25,yy+23,{size:12,w:500,fill:A.tx});
    const bx=dx+26,bw=D-52;s+=R(bx,yy+38,bw,7,{r:3.5,fill:A.inset})+R(bx+bw*base,yy+38,bw*(mod-base),7,{fill:SG.cv,op:.45})+R(bx+bw*base-1,yy+34,3,15,{r:1,fill:A.tx})+R(bx+bw*now-1,yy+34,3,15,{r:1,fill:SG.cv});
    return s+mono('base '+base.toFixed(2),bx,yy+63)+mono('now '+now.toFixed(2),bx+bw/2,yy+63,{a:'middle',fill:SG.cv})+mono(t,bx+bw,yy+63,{a:'end'})};
  if(carry){o+=R(dx+12,y,D-24,72,{r:8,st:SG.cv,d:'5 4'})+T('Brightness',dx+26,y+23,{size:13,w:600,fill:A.tx})+T('Drop the cable here or on the node to link it.',dx+26,y+47,{size:12.5,fill:A.tx2})}
  else o+=card(y,'Brightness','ADSR Level','value',.2,.9,.64,'+0.70',pick);
  y+=80;o+=card(y,'Scale','Bloom','value',.3,.8,.55,'+0.50');y+=72+28;
  o+=lab('FROM THE RACK',dx+16,y)+mono(linked?'2':'1',W-16,y,{a:'end',fill:A.tx3});y+=10;
  const ls=[['event','Sequencer Step','Ring Spawn']];if(linked)ls.unshift(['value','ADSR Level','Field Brightness']);
  ls.forEach(([k,a,b],i)=>{const yy=y+i*32;o+=sock(k,dx+25,yy+16,true,.85)+T(a,dx+42,yy+20.5,{size:12.5,w:500,fill:A.tx})+arrow(dx+168,yy+20.5)+T(b,dx+188,yy+20.5,{size:12.5,w:500,fill:A.tx})+icon('jump',W-34,yy+9,A.tx2,.9)});
  o+=strip(W,H);
  if(pick)o+=picker(44,62,300,B);
  if(carry){const t=TABS.Video,c=SG.cv,ex=B.x,ey=B.y,d=`M${t.x},${t.y}C${t.x+10},200 459,120 459,290C459,400 380,371 320,371C190,371 186,262 ${ex-2},${ey}`;
    o+=`<path d="${d}" stroke="${c}" stroke-opacity=".14" stroke-width="13" fill="none"/><path d="${d}" stroke="${mix(c,'#000000',.35)}" stroke-width="6.5" fill="none"/><path d="${d}" stroke="${c}" stroke-width="4.8" fill="none"/><path d="${d}" stroke="rgba(255,255,255,.28)" stroke-width="1.1" fill="none" transform="translate(-.6,-.8)"/><circle cx="${ex}" cy="${ey}" r="8" fill="${c}"/><circle cx="${ex}" cy="${ey}" r="3.4" fill="${mix(c,'#000000',.3)}"/>`;
    o+=pointer(ex+3,ey+4);
    const bx=22,by=ey-62;o+=R(bx,by,196,50,{r:8,fill:A.raised,st:A.line2})+T('ADSR Out → Brightness',bx+12,by+21,{size:12.5,w:600,fill:A.tx})+T('Release to link',bx+12,by+39,{size:12,fill:A.tx2});
    o+=R(16,top+14,206,30,{r:8,fill:A.raised,st:SG.cv})+sock('value',34,top+29,true,.85)+T('Carrying ADSR Out from Rack',48,top+33.5,{size:12,w:500,fill:A.tx})}
  return o}
function picker(x,y,w,B){let s=`<g filter="url(#sh)">`+R(x,y,w,382,{r:10,fill:A.surf,st:A.line2})+'</g>';
  s+=T('What moves Brightness?',x+14,y+25,{size:14,w:600,fill:A.tx})+icon('x',x+w-28,y+12,A.tx2,.9);
  s+=R(x+12,y+38,w-24,30,{r:7,fill:A.inset,st:acc.c,sw:1.5})+icon('search',x+20,y+45,A.tx3)+T('Search signals',x+42,y+57.5,{size:13,fill:A.tx3});
  let c=y+90;const row=(k,m,n,note,tr,sel)=>{if(sel)s+=R(x+6,c-14,w-12,30,{r:6,fill:A.raised,st:SG.cv});s+=sock(k,x+23,c+1,true,.85)+T(m,x+40,c+5,{size:12.5,w:600,fill:A.tx});const nx=x+40+tw(m,12.5,600)+7;s+=T(n,nx,c+5,{size:12.5,fill:sel?A.tx:A.tx2});
    if(note)s+=T(note,x+w-16,c+5,{size:11.5,fill:A.tx2,a:'end'});
    if(tr){const tx=x+w-86,ww=70;let d='';for(let i=0;i<=40;i++){const f=i/40,g=tr(f);d+=(i?'L':'M')+(tx+f*ww).toFixed(1)+','+(c+9-g*16).toFixed(1)}s+=`<path d="${d}" fill="none" stroke="${COL[k]}" stroke-width="1.6"/>`}if(sel)PICK={x:x+w-6,y:c+1};c+=31};
  const sec=t=>{s+=lab(t,x+14,c+3,{size:11.5});c+=25};
  const env=f=>{f=f*2.6%1;return f<.08?f/.08:f<.7?.62+.38*Math.exp(-(f-.08)*9):.62*Math.exp(-(f-.7)*11)};
  sec('ON BOTH SIDES');row('value','Bloom','macro','',f=>.5);row('value','Beat','phase','',f=>f*4%1);
  c+=4;sec('IN THE RACK');row('value','ADSR','Level','',env,true);row('value','Sequencer','Velocity','',f=>[.9,.5,.7,.7,.9,.3,.5,.7][Math.min(7,Math.floor(f*8))]);row('event','Sequencer','Step','adds a pulse');row('sound','VCA','Out','as loudness');
  s+=R(x,y+382-46,w,1,{fill:A.line})+T('Linking puts a small Video mark on ADSR',x+14,y+382-26,{size:12,fill:A.tx2})+T('in the rack. The sound does not change.',x+14,y+382-10,{size:12,fill:A.tx2});
  s+=wire('value',PICK,B,{ghost:1})+sock('value',PICK.x,PICK.y,true)+sock('value',B.x,B.y,true)+pointer(x+w-104,PICK.y+4);return s}
let PICK;
/* ---------- 4 perform ---------- */
function perform(){const W=1280,H=800,o0=chrome(W,H,'perform',{status:['Voices 4 / 8','Picture on Display 2'],hint:[['1 – 4','cues'],['F8','blackout']]});let o=o0;const top=TB+14,bot=H-SB-14,g=14,L=16,RR=W-16;
  const card=(x,y,w,h,t,r)=>R(x,y,w,h,{r:10,fill:A.surf,st:A.line})+(t?lab(t,x+16,y+25):'')+(r?mono(r,x+w-16,y+25,{a:'end',fill:A.tx3}):'');
  const lw=288;o+=card(L,top,lw,168,'TRANSPORT');
  o+=T('124.0',L+16,top+84,{size:48,w:600,fill:A.tx})+mono('BPM',L+16+tw('124.0',48,600)+10,top+84,{size:12,fill:A.tx3})+mono('17 . 3',L+162,top+132,{size:18,w:500,fill:A.tx});for(let i=0;i<4;i++)o+=R(L+162+i*17,top+141,11,11,{r:3,fill:i===2?acc.c:A.inset});
  o+=`<circle cx="${L+38}" cy="${top+130}" r="22" fill="${acc.c}"/>`+icon('stop',L+30,top+122,acc.ink)+`<circle cx="${L+92}" cy="${top+130}" r="18" fill="${A.raised}" stroke="${A.line}"/>`+icon('restart',L+84,top+122,A.tx,1,1.2);
  const cy=top+168+g,ch=bot-cy;o+=card(L,cy,lw,ch,'CUES','next bar');
  const cs=[['Intro','Pattern A · Bloom 0.10','Ready'],['Build','Pattern A · Bloom 0.30','Ready'],['Drop','Pattern B · Bloom 0.50','Playing'],['Outro','Pattern C · Bloom 0.05','Queued']],h1=(ch-40-54-3*10)/4;
  cs.forEach(([n,d,s],i)=>{const y=cy+40+i*(h1+10),on=s==='Playing',q=s==='Queued',ik=on?acc.ink:A.tx2;o+=R(L+14,y,lw-28,h1,{r:8,fill:on?acc.c:A.raised,st:on||q?acc.c:A.line,sw:q?2:1})+T(n,L+30,y+32,{size:18,w:600,fill:on?acc.ink:A.tx})+mono(String(i+1),L+lw-30,y+31,{a:'end',size:13,fill:on?acc.ink:A.tx3})+mono(d,L+30,y+h1-18,{fill:ik})+mono(s,L+lw-30,y+h1-18,{a:'end',fill:q?acc.c:ik})});
  o+=R(L+14,bot-44,lw-28,32,{r:7,st:A.line2})+T('Add cue from what plays',L+lw/2,bot-23.5,{size:12.5,w:500,fill:A.tx2,a:'middle'});
  const px=L+lw+g,pw=404,mh=372;
  o+=card(px,top,pw,mh,'MACRO','CC 20');const mx=px+pw/2,my=top+158;o+=knobS(mx,my,82,.5,{g:13,lw:8,pw:4})+T('0.50',mx,my+8,{f:MONO,size:20,w:500,fill:A.tx,a:'middle'});
  o+=T('Bloom',mx,top+292,{size:24,w:600,fill:A.tx,a:'middle'});
  const tr=(x,vid,t,v)=>{let s=R(x,top+314,(pw-42)/2,40,{r:8,fill:A.inset});s+=vid?R(x+13,top+330,9,9,{r:1.5,fill:VID}):`<circle cx="${x+17}" cy="${top+334.5}" r="4.5" fill="${SG.cv}"/>`;return s+T(t,x+30,top+338.5,{size:12.5,w:500,fill:A.tx})+mono(v,x+(pw-42)/2-12,top+338.5,{a:'end'})};
  o+=tr(px+16,0,'SVF Cutoff','+40 %')+tr(px+26+(pw-42)/2,1,'Field Scale','+50 %');
  const qx=px+pw+g,qw=RR-qx;o+=card(qx,top,qw,mh,'PICTURE')+R(qx+qw-72,top+11,58,20,{r:10,fill:'rgba(92,203,138,.12)'})+`<circle cx="${qx+qw-60}" cy="${top+21}" r="3.5" fill="${GOOD}"/>`+T('Live',qx+qw-50,top+25.5,{size:12,w:500,fill:GOOD});
  const iw=qw-28,ih=272,wv=Math.round(ih*16/9);o+=img('big',qx+(qw-wv)/2,top+40,wv,ih,6);const by=top+40+ih+12,bh=36,w2=96,sw0=iw-2*w2-20;
  const bt=(x,w,t)=>R(x,by,w,bh,{r:7,fill:A.raised,st:A.line})+T(t,x+w/2,by+22.5,{size:13,w:600,fill:A.tx,a:'middle'});
  o+=R(qx+14,by,sw0,bh,{r:7,fill:A.raised,st:A.line})+icon('screen',qx+26,by+10,A.tx2)+T('Display 2, full screen',qx+52,by+22.5,{size:13,w:500,fill:A.tx})+icon('chev',qx+14+sw0-28,by+10,A.tx2)+bt(qx+24+sw0,w2,'Freeze')+bt(qx+34+sw0+w2,w2,'Blackout');
  const ky=top+mh+g,kh=138,kw=RR-px;o+=card(px,ky,kw,kh,'PINNED CONTROLS');
  [['SVF Resonance','0.30',.3,0],['ADSR Release','420 ms',.5,0],['Ring Life','2 beats',.5,1],['Feedback Amount','0.86',.86,1]].forEach(([n,v,q,vid],i)=>{const cw=(kw-20)/4,cx=px+10+i*cw;o+=knobS(cx+48,ky+82,26,q,{g:6,lw:3.5,pw:2.5});let nx=cx+92;if(vid){o+=R(nx,ky+69,8,8,{r:1.5,fill:VID});nx+=13}o+=T(n,nx,ky+77.5,{size:13,w:600,fill:A.tx})+mono(v,cx+92,ky+97,{size:12})});
  const sy=ky+kh+g,sh=bot-sy;o+=card(px,sy,kw,sh,'SEQUENCER');['A','B','C','D'].forEach((b,k)=>{const x=px+16+(k%2)*42,y=sy+40+Math.floor(k/2)*42,on=k===1;o+=R(x,y,36,36,{r:8,fill:on?acc.c:A.raised,st:on?acc.c:A.line})+T(b,x+18,y+23,{f:MONO,size:14,w:500,fill:on?acc.ink:A.tx2,a:'middle'})});
  const sx=px+112,sw=(kw-112-12)/8;[1,.55,0,.78,1,.3,.55,.78].forEach((v,i)=>{const x=sx+i*sw,y=sy+14,h=sh-28;o+=R(x+3,y,sw-6,h,{r:5,fill:A.inset});if(v)o+=R(x+3,y+h*(1-v),sw-6,h*v,{r:5,fill:SG.gate,op:.5+.5*v});if(i===4)o+=R(x+.5,y-2.5,sw-1,h+5,{r:7,st:A.tx,sw:1.5})});
  return o}
const defs=`<defs><radialGradient id="cap-hyb-d" cx=".4" cy=".3" r=".85"><stop offset="0" stop-color="#3A3D43"/><stop offset="1" stop-color="#1B1C20"/></radialGradient><linearGradient id="glass" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".05"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></linearGradient><pattern id="dots" width="24" height="24" patternUnits="userSpaceOnUse"><circle cx="12" cy="12" r="1" fill="#24262A"/></pattern><filter id="sh" x="-20%" y="-20%" width="140%" height="150%"><feDropShadow dx="0" dy="10" stdDeviation="14" flood-color="#000" flood-opacity=".6"/></filter></defs>`;
const PG={'1-audio':[rack,1440,900,'Rack workspace'],'2-video':[()=>video('base'),1440,900,'Video workspace'],'3-link':[()=>video('pick'),1440,900,'Linking a signal from Video'],'3b-link-from-rack':[()=>video('carry'),1440,900,'Carrying a cable from the rack'],'4-perform':[perform,1280,800,'Perform']};
document.fonts.ready.then(()=>{const p=PG[PAGE],s=p[0]();document.title='kabl: '+p[3];document.getElementById('app').innerHTML=`<svg xmlns="http://www.w3.org/2000/svg" width="${p[1]}" height="${p[2]}" viewBox="0 0 ${p[1]} ${p[2]}">${defs}${s}</svg>`});
