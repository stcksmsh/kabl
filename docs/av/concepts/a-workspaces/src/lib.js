const SANS='IBM Plex Sans',MONO='IBM Plex Mono',COND='IBM Plex Sans Condensed';
const ff=f=>`'${f}', ${f===MONO?'ui-monospace, monospace':'system-ui, sans-serif'}`;
const ctx=document.createElement('canvas').getContext('2d');
const tw=(s,size,w=500,f=SANS,ls=0)=>{ctx.font=`${w} ${size}px "${f}"`;return ctx.measureText(s).width+ls*size*s.length};
const esc=s=>String(s).replace(/&/g,'&amp;').replace(/</g,'&lt;');
const hx=h=>[1,3,5].map(i=>parseInt(h.slice(i,i+2),16));
const mix=(a,b,t)=>'#'+hx(a).map((v,i)=>Math.round(v+(hx(b)[i]-v)*t).toString(16).padStart(2,'0')).join('');

/* ---------- tokens ---------- */
const APPS={
 graphite:{name:'Graphite',dark:true,bg:'#111214',bar:'#17181B',surf:'#1A1B1E',raised:'#232529',inset:'#0F1012',line:'#2A2C31',line2:'#393C42',tx:'#ECEAE6',tx2:'#A29F99',tx3:'#6F6D68',rack:'#0C0D0E',rail:'#1B1C1F',hole:'#060607',
   sig:{audio:'#F59E3B',cv:'#38C6B2',gate:'#A68BFA',pitch:'#5BA8F7'}},
 paper:{name:'Paper',dark:false,bg:'#ECEAE5',bar:'#F7F6F2',surf:'#FBFAF7',raised:'#FFFFFF',inset:'#E4E1DA',line:'#DCD8D0',line2:'#C8C4BB',tx:'#1A1917',tx2:'#5F5C56',tx3:'#8E8A83',rack:'#DCD9D2',rail:'#C9C5BC',hole:'#A39E94',
   sig:{audio:'#D9781C',cv:'#12958A',gate:'#7651D6',pitch:'#2F7FD6'}}
};
const ACC={amber:{c:'#F2A33A',ink:'#1C1206'},coral:{c:'#FF6B3D',ink:'#1F0B04'},cyan:{c:'#33C1D8',ink:'#04181C'}};
const FAM={osc:'#E07A5F',filter:'#7FB59A',env:'#9D8DF1',timing:'#5FA8D3',amp:'#E3BE5C',fx:'#B9B2A6'};
function faceStyle(kind,A,acc){
  if(kind==='graphite')return{kind,capId:'cap-graphite',base:A.dark?'#1D1E21':'#242528',edge:A.dark?'#2C2E33':'#141517',hi:'rgba(255,255,255,.06)',ink:'#ECEAE6',ink2:'#9C9A94',
    well:'#0C0D0F',wellEdge:'#2C2E33',track:'rgba(255,255,255,.12)',arc:'#ECEAE6',skirt:'#0E0F11',cap:['#3B3D42','#18191C'],pointer:'#F4F2ED',
    nut:'#33353A',nutEdge:'#4A4D53',hole:'#050506',tray:'#18191C',plate:'#131416',segT:'#0F1012',segOn:'#E8E6E1',segInk:'#141414',segTx:'#A09E98',trace:acc.c,stripe:true,screws:false,shadow:.4};
  if(kind==='alu')return{kind,capId:'cap-alu',base:'url(#alu)',edge:'#8E8E89',hi:'rgba(255,255,255,.55)',ink:'#121212',ink2:'#4B4B48',
    well:'#101113',wellEdge:'#7E7E79',track:'rgba(0,0,0,.16)',arc:'#121212',skirt:'#141414',cap:['#4A4B4F','#0F1011'],pointer:'#FFFFFF',
    nut:'#EDEDE9',nutEdge:'#8A8A85',hole:'#0A0A0A',tray:'#C2C2BD',plate:'#B3B3AD',segT:'#2B2C2F',segOn:'#F3F3EF',segInk:'#121212',segTx:'#C9C9C4',trace:acc.c,stripe:true,screws:true,shadow:.35};
  const ink=A.tx, edge=A.dark?'rgba(236,234,230,.26)':'rgba(26,25,23,.3)';
  if(kind==='hybrid')return{kind,line:true,capId:A.dark?'cap-hyb-d':'cap-hyb-l',base:A.dark?'rgba(255,255,255,.022)':'rgba(255,255,255,.4)',edge,hi:'rgba(0,0,0,0)',ink,ink2:A.tx2,
    well:'none',wellEdge:edge,track:edge,arc:acc.c,skirt:A.dark?'#141518':'#D6D2C9',pointer:A.dark?'#F2F0EB':'#1A1917',
    nut:A.dark?'#2B2D32':'#FFFFFF',nutEdge:A.dark?'#45484E':A.line2,hole:A.dark?'#050506':'#24232A',tray:'none',plate:'none',
    segT:A.dark?A.inset:'#D6D2C8',segOn:acc.c,segInk:acc.ink,segTx:A.tx2,trace:acc.c,stripe:false,screws:false,shadow:A.dark?.45:.14};
  return{kind,line:true,base:A.dark?'rgba(255,255,255,.018)':'rgba(255,255,255,.35)',edge,hi:'rgba(0,0,0,0)',ink,ink2:A.tx2,well:'none',wellEdge:edge,track:edge,arc:acc.c,skirt:'none',cap:null,pointer:ink,
    nut:'none',nutEdge:'none',hole:A.rack,tray:'none',plate:'none',segT:'none',segOn:acc.c,segInk:acc.ink,segTx:A.tx2,trace:acc.c,stripe:false,screws:false,shadow:0};
}
const COMBOS=[['graphite','graphite','Studio graphite'],['graphite','alu','Instrument aluminium'],['graphite','outline','Signal'],['paper','graphite','Console'],['paper','alu','Daylight aluminium'],['paper','outline','Drafting'],['graphite','hybrid','Signal solid'],['paper','hybrid','Drafting solid']];
const comboName=(a,f)=>COMBOS.find(c=>c[0]===a&&c[1]===f)[2];

/* ---------- icons (16 px box, stroke) ---------- */
const IC={
 undo:'M5 6H10.5A3.5 3.5 0 0 1 10.5 13H7M5 6L7.5 3.5M5 6L7.5 8.5',
 redo:'M11 6H5.5A3.5 3.5 0 0 0 5.5 13H9M11 6L8.5 3.5M11 6L8.5 8.5',
 search:'M7 2.5A4.5 4.5 0 1 1 7 11.5A4.5 4.5 0 1 1 7 2.5M10.3 10.3L14 14',
 plus:'M8 3V13M3 8H13', minus:'M3 8H13',
 play:'M5 3.5L12.5 8L5 12.5Z', stop:'M4 4H12V12H4Z', restart:'M4 3.5V12.5M12 3.5L6 8L12 12.5Z',
 cable:'M3 4.5A1.5 1.5 0 1 1 3 4.49M13 11.5A1.5 1.5 0 1 1 13 11.49M4.3 5.2C8 6 8 10 11.7 10.8',
 route:'M2.5 4H8M2.5 8H11M2.5 12H6M10.5 4A1.3 1.3 0 1 1 10.5 3.99M13.5 8A1.3 1.3 0 1 1 13.5 7.99M8.5 12A1.3 1.3 0 1 1 8.5 11.99',
 info:'M8 2A6 6 0 1 1 8 14A6 6 0 1 1 8 2M8 7.2V11.2M8 4.8V5',
 target:'M8 2V5M8 11V14M2 8H5M11 8H14M8 5.5A2.5 2.5 0 1 1 8 10.5A2.5 2.5 0 1 1 8 5.5',
 chev:'M4.5 6.5L8 10L11.5 6.5', fit:'M2.5 6V2.5H6M10 2.5H13.5V6M13.5 10V13.5H10M6 13.5H2.5V10',
 midi:'M8 2A6 6 0 1 1 8 14A6 6 0 1 1 8 2M5.5 7.5V7.4M10.5 7.5V7.4M8 5.5V5.4M6.2 10.2V10.1M9.8 10.2V10.1',
 save:'M8 2.5V10M5 7L8 10L11 7M3 12.5H13', grid:'M3 3H7V7H3ZM9 3H13V7H9ZM3 9H7V13H3ZM9 9H13V13H9Z', heart:'M8 13L3 8A2.8 2.8 0 0 1 8 4.5A2.8 2.8 0 0 1 13 8Z'
};
const icon=(n,x,y,col,s=1,w=1.5)=>`<path d="${IC[n]}" transform="translate(${x},${y}) scale(${s})" fill="${n==='play'||n==='stop'||n==='restart'?col:'none'}" stroke="${col}" stroke-width="${w/s}" stroke-linecap="round" stroke-linejoin="round"/>`;
const T=(s,x,y,o={})=>`<text x="${x}" y="${y}" font-family="${ff(o.f||SANS)}" font-size="${o.size||12}" font-weight="${o.w||400}" fill="${o.fill}" text-anchor="${o.a||'start'}"${o.ls?` letter-spacing="${o.ls}em"`:''}${o.op!=null?` fill-opacity="${o.op}"`:''}>${esc(s)}</text>`;

/* ---------- faces ---------- */
const FACE_H=340, M=12;
const HALO=[];
function drawFace(id,X,Y,z,A,F,acc,J){const hal=t=>{HALO.push(`<g transform="translate(${X},${Y}) scale(${z})"><g stroke="${A.rack}" stroke-width="4" stroke-linejoin="round" paint-order="stroke">${t}</g></g>`);return t};
  const sp=FACES[id], w=sp.w, compact=z<0.864, wide=w>=480, BOT=wide?278:236;
  const fs=b=>compact?Math.max(b,9.5/z):b;
  let o='';const P=s=>o+=s;
  const ink=F.ink, famCol=F.line?(A.dark?mix(FAM[sp.fam],'#FFFFFF',.15):mix(FAM[sp.fam],'#000000',.35)):FAM[sp.fam];
  // surface
  if(F.shadow)P(`<rect x="1" y="3" width="${w-2}" height="${FACE_H}" rx="4" fill="rgba(0,0,0,${F.shadow*.5})"/>`);
  P(`<rect x=".5" y=".5" width="${w-1}" height="${FACE_H-1}" rx="4" fill="${F.base}" stroke="${F.edge}"/>`);
  if(!F.line)P(`<rect x="1.5" y="1.5" width="${w-3}" height="1" fill="${F.hi}"/>`);
  if(F.stripe)P(`<path d="M4.5,.5H${w-4.5}A4,4 0 0 1 ${w-.5},4.5V4H.5V4.5A4,4 0 0 1 4.5,.5Z" fill="${famCol}"/><rect x=".5" y="3" width="${w-1}" height="1" fill="${famCol}"/>`);
  if(F.screws)for(const [sx,sy] of [[8,10],[w-8,10],[8,FACE_H-8],[w-8,FACE_H-8]])P(`<circle cx="${sx}" cy="${sy}" r="2.6" fill="#B9B9B4" stroke="#8A8A85" stroke-width=".8"/><path d="M${sx-1.5},${sy}H${sx+1.5}" stroke="#77776F" stroke-width=".8"/>`);
  // header
  let rx=w-M;
  if(sp.send){const cw=34;rx-=cw;P(`<rect x="${rx}" y="13" width="${cw}" height="18" rx="9" fill="none" stroke="${F.edge}"/><rect x="${rx+8}" y="18" width="8" height="8" rx="1.5" fill="${VID}"/>`+T(String(sp.send),rx+24,26,{f:MONO,size:11,w:500,fill:F.ink2,a:'middle'}));rx-=8}
  if(sp.more){const t='+'+sp.more,cw=Math.max(24,tw(t,fs(11),500,MONO)+10);rx-=cw;
    P(`<rect x="${rx}" y="13" width="${cw}" height="18" rx="9" fill="none" stroke="${F.line?F.edge:(F.kind==='alu'?'rgba(0,0,0,.25)':'rgba(255,255,255,.18)')}"/>`+T(t,rx+cw/2,13+9+fs(11)*.36,{f:MONO,size:fs(11),w:500,fill:F.ink2,a:'middle'}));rx-=8}
  function seg(x,y,ww,h,opts,sel,cap){
    const n=opts.length,sw=ww/n,tsz=fs(11),fit=opts.every(t=>tw(t,tsz,500,MONO)<=sw-4);
    if(F.segT==='none')P(`<rect x="${x}" y="${y}" width="${ww}" height="${h}" rx="${h/2}" fill="none" stroke="${F.edge}"/>`);
    else P(`<rect x="${x}" y="${y}" width="${ww}" height="${h}" rx="${h/2}" fill="${F.segT}"/>`);
    opts.forEach((t,i)=>{const sx=x+i*sw;if(i===sel)P(`<rect x="${sx+2}" y="${y+2}" width="${sw-4}" height="${h-4}" rx="${(h-4)/2}" fill="${F.segOn}"/>`);
      if(fit)P(T(t,sx+sw/2,y+h/2+tsz*.36,{f:MONO,size:tsz,w:500,fill:i===sel?F.segInk:F.segTx,a:'middle'}))});
  }
  if(sp.hseg){const ww=88;rx-=ww;seg(rx,13,ww,18,sp.hseg,0);rx-=8}
  if(sp.body==='seq'){const groups=[['EDIT',['A','B','C','D'],0],['PLAY',['A','B','C','D'],1],['PAGE',['1','2','3','4'],0]];
    for(const [cap,op,sel] of groups.reverse()){const ww=84;rx-=ww;seg(rx,13,ww,18,op,sel);const cw=tw(cap,fs(10),500,MONO);rx-=cw+6;
      if(!compact||cw<40)P(T(cap,rx,13+9+fs(10)*.36,{f:MONO,size:fs(10),w:500,fill:F.ink2}));rx-=14}}
  const tsize=compact?Math.max(13,10.5/z):13, lsp=.07;
  let title=sp.title.toUpperCase(); if(tw(title,tsize,600,COND,lsp)>rx-M-6)title=sp.short.toUpperCase();
  if(tw(title,tsize,600,COND,lsp)<=rx-M-4)P(T(title,M,14+tsize*.85,{f:COND,size:tsize,w:600,fill:F.stripe?ink:famCol,ls:lsp}));
  // well
  function well(x,y,ww,hh){
    if(F.line){P(`<rect x="${x}" y="${y}" width="${ww}" height="${hh}" rx="4" fill="none" stroke="${F.edge}"/>`);return}
    P(`<rect x="${x}" y="${y}" width="${ww}" height="${hh}" rx="4" fill="${F.well}" stroke="${F.wellEdge}"/>`);
    P(`<rect x="${x+1}" y="${y+1}" width="${ww-2}" height="${hh*.42}" rx="3" fill="url(#glass)"/>`);
  }
  const glow=d=>F.line?`<path d="${d}" stroke="${F.trace}" stroke-opacity=".18" stroke-width="7" fill="none" stroke-linejoin="round" stroke-linecap="round"/>`:'';
  const trace=(d,fill)=>{if(fill)P(`<path d="${fill}" fill="${F.trace}" fill-opacity="${F.line?.08:.14}"/>`);P(glow(d)+`<path d="${d}" stroke="${F.trace}" stroke-width="2" fill="none" stroke-linejoin="round" stroke-linecap="round"/>`)};
  if(sp.well){const x=M,y=52,ww=w-2*M,hh=64;well(x,y,ww,hh);
    const gl=F.line?F.edge:'rgba(255,255,255,.06)';let g='';for(let i=1;i<6;i++)g+=`M${x+ww*i/6},${y+4}V${y+hh-4}`;for(let j=1;j<3;j++)g+=`M${x+4},${y+hh*j/3}H${x+ww-4}`;
    if(sp.well!=='meters'&&sp.well!=='stereo')P(`<path d="${g}" stroke="${gl}" stroke-opacity="${F.line?.4:1}" fill="none"/>`);
    const b=y+hh-10,t=y+10;
    if(sp.well==='saw'){let d='';for(let i=0;i<3;i++){const x0=x+10+i*(ww-20)/3;d+=`${i?'L':'M'}${x0},${b}L${x0+(ww-20)/3},${t}`}trace(d+`L${x+ww-10},${b}`)}
    if(sp.well==='svf'){let d='';for(let i=0;i<=48;i++){const f=i/48,fc=.58,q=2.2,gg=1/Math.sqrt((1-(f/fc)**2)**2+((f/fc)/q)**2);let yy=b-Math.min(1.2,gg*.5)*(b-t);if(f>fc)yy=Math.min(b+4,yy+(f-fc)*80);d+=(i?'L':'M')+(x+8+f*(ww-16)).toFixed(1)+','+yy.toFixed(1)}
      trace(d,d+`L${x+ww-8},${b+4}L${x+8},${b+4}Z`)}
    if(sp.well==='adsr'){const X=[x+10,x+28,x+60,x+ww-50,x+ww-10],sy=t+(b-t)*.38,d=`M${X[0]},${b}L${X[1]},${t}Q${X[1]+10},${sy} ${X[2]},${sy}L${X[3]},${sy}Q${X[3]+14},${b-4} ${X[4]},${b}`;trace(d,d+`L${X[0]},${b}Z`);
      P(`<line x1="${X[2]+28}" y1="${y+6}" x2="${X[2]+28}" y2="${y+hh-6}" stroke="${F.line?F.ink2:'#FFFFFF'}" stroke-opacity=".4"/><circle cx="${X[2]+28}" cy="${sy}" r="3.4" fill="${F.trace}"/>`)}
    if(sp.well==='taps'){for(let i=0;i<7;i++){const xx=x+16+i*(ww-32)/6,hh2=(b-t)*Math.pow(.68,i);P(`<rect x="${xx-2}" y="${b-hh2}" width="4" height="${hh2}" rx="2" fill="${F.trace}" fill-opacity="${1-i*.1}"/>`)}}
    if(sp.well==='tail'){let d='';for(let i=0;i<=60;i++){const f=i/60,a=Math.exp(-f*3.2)*(b-t)*.5*(1+.5*Math.sin(i*2.7)*(.6+.4*Math.cos(i*.9)));d+=(i?'L':'M')+(x+8+f*(ww-16)).toFixed(1)+','+((t+b)/2-a*(i%2?1:-1)).toFixed(1)}trace(d)}
    if(sp.well==='meters'||sp.well==='stereo'){const n=sp.well==='meters'?4:2,pitch=sp.well==='meters'?(w-2*M)/4:44,lv=sp.well==='meters'?[.72,.55,.9,.3]:[.78,.74],x0=sp.well==='meters'?M:w/2-44;
      for(let i=0;i<n;i++){const cx=x0+pitch*(i+.5),bw=sp.well==='meters'?8:14,segs=14,sh=(hh-14)/segs;for(let s=0;s<segs;s++){const on=s/segs<lv[i],c=s>=12?'#E5533C':s>=10?F.trace:(A.dark||!F.line?'#5CCB8A':'#2E9E5E');
        P(`<rect x="${cx-bw/2}" y="${b+3-(s+1)*sh}" width="${bw}" height="${sh-1.6}" rx="1" fill="${c}" fill-opacity="${on?.95:(F.line?.12:.16)}"/>`)}}
      if(sp.well==='stereo'&&!compact){P(T('L',w/2-22,y+hh-1,{f:MONO,size:9.5,fill:F.line?F.ink2:'#9C9A94',a:'middle'})+T('R',w/2+22,y+hh-1,{f:MONO,size:9.5,fill:F.line?F.ink2:'#9C9A94',a:'middle'}))}}
  }
  // knob
  function knob(cx,cy,r,v,mod){
    const a0=-225*Math.PI/180,sw=270*Math.PI/180,ar=r+3.5,pt=(a,rr)=>[cx+Math.cos(a)*rr,cy+Math.sin(a)*rr];
    const arc=(t0,t1,rr)=>{const A0=a0+sw*t0,B=a0+sw*t1,[x0,y0]=pt(A0,rr),[x1,y1]=pt(B,rr);return `M${x0.toFixed(2)},${y0.toFixed(2)}A${rr},${rr} 0 ${(B-A0)>Math.PI?1:0} 1 ${x1.toFixed(2)},${y1.toFixed(2)}`};
    if(F.kind==='hybrid'&&A.dark)P(`<path d="${arc(0,v,ar)}" stroke="${F.arc}" stroke-opacity=".22" stroke-width="7" fill="none" stroke-linecap="round"/>`);
    P(`<path d="${arc(0,1,ar)}" stroke="${F.track}" stroke-width="2.5" fill="none" stroke-linecap="round"/><path d="${arc(0,v,ar)}" stroke="${F.arc}" stroke-width="2.5" fill="none" stroke-linecap="round"/>`);
    if(mod){P(`<path d="${arc(v,mod[0],ar)}" stroke="${A.sig.cv}" stroke-width="2.5" fill="none" stroke-linecap="round"/>`);const [lx,ly]=pt(a0+sw*mod[1],ar);P(`<circle cx="${lx}" cy="${ly}" r="3" fill="${A.sig.cv}"/>`)}
    if(F.kind==='outline'){P(`<circle cx="${cx}" cy="${cy}" r="${r}" fill="${A.rack}" fill-opacity=".6" stroke="${F.ink}" stroke-opacity=".55" stroke-width="1.3"/>`)}
    else{P(`<circle cx="${cx}" cy="${cy+2}" r="${r+.5}" fill="rgba(0,0,0,${F.shadow})"/><circle cx="${cx}" cy="${cy}" r="${r}" fill="${F.skirt}"/><circle cx="${cx}" cy="${cy}" r="${r*.78}" fill="url(#${F.capId})"/>`);
      if(F.kind==='alu')P(`<circle cx="${cx}" cy="${cy}" r="${r-.6}" fill="none" stroke="rgba(255,255,255,.12)"/>`);
      if(F.kind==='hybrid')P(`<circle cx="${cx}" cy="${cy}" r="${r-.5}" fill="none" stroke="${A.dark?'rgba(255,255,255,.10)':A.line2}"/>`)}
    const [p0x,p0y]=pt(a0+sw*v,r*.2),[p1x,p1y]=pt(a0+sw*v,r*.72);
    P(`<line x1="${p0x}" y1="${p0y}" x2="${p1x}" y2="${p1y}" stroke="${F.pointer}" stroke-width="${r>18?2.4:2}" stroke-linecap="round"/>`);
  }
  function cell(c,cx,cy,r,pitch){
    knob(cx,cy,r,c.v,c.mod);
    const ls=fs(11),mw=pitch-4;let lab=compact?(c.s||c.l):c.l;if(tw(lab,ls)>mw)lab=c.s&&tw(c.s,ls)<=mw?c.s:null;
    if(lab)P(hal(T(lab,cx,cy-r-3.5-4-ls*.22,{size:ls,w:500,fill:ink,a:'middle'})));
    if(!compact&&c.val&&tw(c.val,11,400,MONO)<=mw)P(hal(T(c.val,cx,cy+r+3.5+4+9,{f:MONO,size:11,fill:F.ink2,a:'middle'})));
  }
  if(sp.rows){const top=sp.well?124:52;const hgt=row=>row.seg?20:Math.max(...row.map(c=>2*(c.size||(row.length<=2?24:row.length===3?20:16))+34));
    const hs=sp.rows.map(hgt),tot=hs.reduce((a,b)=>a+b,0)+8*(hs.length-1);let y=top+Math.max(0,(BOT-top-tot)/2);
    sp.rows.forEach((row,i)=>{if(row.seg)seg(M,y,w-2*M,20,row.seg,row.sel);else{const n=row.length,pitch=(w-2*M)/n,rs=row.map(c=>c.size||(n<=2?24:n===3?20:16)),rm=Math.max(...rs),cy=y+17.5+rm+(compact?Math.max(0,9.5/z*1.1-12):0);
      row.forEach((c,k)=>cell(c,M+pitch*(k+.5),cy,rs[k],pitch))}y+=hs[i]+8});}
  if(sp.body==='seq'){
    const steps=[['+0',1,1],['+7',.55,1],['+12',.78,0],['+3',.78,1],['−5',1,1],['+7',.3,1],['+10',.55,0],['+12',.78,1]],play=4,dy=compact?6:0;
    cell({l:'Length',s:'Len',val:'32 steps',v:1},M+56,110+dy,16,112);cell({l:'Gate length',s:'Gate',val:'50 %',v:.5},M+56,200+dy,16,112);
    P(`<line x1="${M+124}" y1="58" x2="${M+124}" y2="${BOT-6}" stroke="${F.edge}"/>`);
    const x0=M+136,cw=(w-M-x0)/8;
    steps.forEach(([p,v,g],i)=>{const cx=x0+cw*(i+.5),on=i===play;
      if(on)P(`<rect x="${cx-cw/2+3}" y="54" width="${cw-6}" height="${BOT-60}" rx="6" fill="${F.trace}" fill-opacity="${F.kind==='alu'?.14:.07}"/>`);
      P(`<circle cx="${cx}" cy="64" r="3" fill="${on?F.trace:F.track}"/>`);
      if(!compact||cw*z>16)P(T(String(i+1),cx,86+(compact?4:0),{f:MONO,size:fs(11),w:500,fill:on?ink:F.ink2,a:'middle'}));
      knob(cx,124+dy,16,(parseInt(p.replace('−','-'))+24)/48);
      if(!compact)P(T(p+' st',cx,159,{f:MONO,size:11,fill:F.ink2,a:'middle'}));
      const gy=176+dy;P(`<rect x="${cx-14}" y="${gy}" width="28" height="16" rx="8" fill="${g?A.sig.gate:(F.kind==='outline'?'none':F.segT)}" ${F.kind==='outline'&&!g?`stroke="${F.edge}"`:''}/>`);
      const vy=204+dy,vh=40;P(`<rect x="${cx-3}" y="${vy}" width="6" height="${vh}" rx="3" fill="${F.track}"/><rect x="${cx-3}" y="${vy+vh*(1-v)}" width="6" height="${vh*v}" rx="3" fill="${A.sig.gate}"/>`);
    });
  }
  // tray
  const lsz=fs(11), lab=(p,pitch,room)=>{const [n,,,s]=p;let t=compact?(s||n):n;if(tw(t,lsz)>pitch-4)t=s&&tw(s,lsz)<=pitch-4?s:null;return lsz*1.1<=room?t:null};
  function jack(cx,cy,type,ch){const c=A.sig[type];J[id+':'+arguments[4]]={x:X+cx*z,y:Y+cy*z,c,ch};
    if(F.kind==='outline'){P(`<circle cx="${cx}" cy="${cy}" r="9" fill="${A.rack}" stroke="${c}" stroke-width="1.6"/>`);if(ch===2)P(`<circle cx="${cx}" cy="${cy}" r="5.6" fill="none" stroke="${c}" stroke-width="1.4"/>`);else P(`<circle cx="${cx}" cy="${cy}" r="4.6" fill="${c}" fill-opacity=".25"/>`);return}
    P(`<circle cx="${cx}" cy="${cy+1.5}" r="11" fill="rgba(0,0,0,${F.shadow*.8})"/><circle cx="${cx}" cy="${cy}" r="10.5" fill="${F.nut}" stroke="${F.nutEdge}"/>`);
    if(ch===2)P(`<circle cx="${cx}" cy="${cy}" r="7.6" fill="${F.hole}" stroke="${c}" stroke-width="1.7"/><circle cx="${cx}" cy="${cy}" r="4.6" fill="none" stroke="${c}" stroke-width="1.7"/>`);
    else P(`<circle cx="${cx}" cy="${cy}" r="7.2" fill="${c}"/><circle cx="${cx}" cy="${cy}" r="5" fill="${F.hole}"/>`)}
  const portLabel=(t,cx,cy)=>{if(t)P(hal(T(t,cx,cy-11-4-lsz*.22,{size:lsz,w:500,fill:ink,a:'middle'})))};
  if(wide){const y=286,h=44,px=w-8-(sp.outs.length*56+8);
    if(F.line)P(`<path d="M${M},${y-4}H${w-M}" stroke="${F.edge}"/><path d="M${px},${y+4}V${y+h-4}" stroke="${F.edge}"/>`);
    else P(`<rect x="8" y="${y}" width="${w-16}" height="${h}" rx="6" fill="${F.tray}"/><path d="M${px},${y}H${w-14}A6,6 0 0 1 ${w-8},${y+6}V${y+h-6}A6,6 0 0 1 ${w-14},${y+h}H${px}Z" fill="${F.plate}"/>`);
    sp.ins.forEach((p,i)=>{const cx=M+56*(i+.5);jack(cx,316,p[1],p[2]===2?2:1,p[0]);portLabel(lab(p,56,316-14-(y+2)),cx,316)});
    sp.outs.forEach((p,i)=>{const cx=px+4+56*(i+.5);jack(cx,316,p[1],p[2]===2?2:1,p[0]);portLabel(lab(p,56,316-14-(y+2)),cx,316)});
  }else{const y=244,h=86;
    if(F.line)P(`<path d="M${M},${y-2}H${w-M}" stroke="${F.edge}"/><path d="M${M},288H${w-M}" stroke="${F.edge}" stroke-dasharray="2 3"/>`);
    else P(`<rect x="8" y="${y}" width="${w-16}" height="${h}" rx="6" fill="${F.tray}"/><path d="M8,288H${w-8}V${y+h-6}A6,6 0 0 1 ${w-14},${y+h}H14A6,6 0 0 1 8,${y+h-6}Z" fill="${F.plate}"/>`);
    const pitch=Math.min(72,(w-2*M)/Math.max(sp.ins.length,sp.outs.length,3));
    sp.ins.forEach((p,i)=>{const cx=M+pitch*(i+.5);jack(cx,273,p[1],p[2]===2?2:1,p[0]);portLabel(lab(p,pitch,273-14-(y+2)),cx,273)});
    sp.outs.forEach((p,i)=>{const cx=M+pitch*(i+.5);jack(cx,316,p[1],p[2]===2?2:1,p[0]);portLabel(lab(p,pitch,316-14-(273+11+(compact?2/z:3))),cx,316)});
  }
  return `<g transform="translate(${X},${Y}) scale(${z})">${o}</g>`;
}
function cables(J,A,F){let o='';
  for(const [fa,pa,fb,pb,type,ch] of PATCH){const a=J[fa+':'+pa],b=J[fb+':'+pb];if(!a||!b)continue;
    const dx=b.x-a.x,dy=b.y-a.y,dist=Math.hypot(dx,dy),sag=Math.min(160,30+dist*.28);
    const d=`M${a.x},${a.y}C${a.x+dx*.15},${a.y+sag} ${b.x-dx*.15},${b.y+sag} ${b.x},${b.y}`, c=A.sig[type];
    if(F.kind==='outline'){o+=`<path d="${d}" stroke="${c}" stroke-opacity=".16" stroke-width="9" fill="none" stroke-linecap="round"/><path d="${d}" stroke="${c}" stroke-width="${ch===2?3.4:2.2}" fill="none" stroke-linecap="round"/>`;
      if(ch===2)o+=`<path d="${d}" stroke="${A.rack}" stroke-width="1" fill="none"/>`;
      for(const p of [a,b])o+=`<circle cx="${p.x}" cy="${p.y}" r="4.2" fill="${c}"/>`}
    else{if(F.kind==='hybrid'&&A.dark)o+=`<path d="${d}" stroke="${c}" stroke-opacity=".14" stroke-width="12" fill="none" stroke-linecap="round"/>`;
      o+=`<path d="${d}" stroke="rgba(0,0,0,.35)" stroke-width="${ch===2?8:6.5}" fill="none" transform="translate(0,3)" stroke-linecap="round"/><path d="${d}" stroke="${mix(c,'#000000',.35)}" stroke-width="${ch===2?8:6}" fill="none" stroke-linecap="round"/><path d="${d}" stroke="${c}" stroke-width="${ch===2?6.4:4.6}" fill="none" stroke-linecap="round"/>`;
      if(ch===2)o+=`<path d="${d}" stroke="${mix(c,'#000000',.45)}" stroke-width="1.4" fill="none"/>`;else o+=`<path d="${d}" stroke="rgba(255,255,255,.28)" stroke-width="1.1" fill="none" transform="translate(-.6,-.8)"/>`;
      for(const p of [a,b])o+=`<circle cx="${p.x}" cy="${p.y+1.2}" r="7.6" fill="rgba(0,0,0,.35)"/><circle cx="${p.x}" cy="${p.y}" r="7.2" fill="${c}"/><circle cx="${p.x}" cy="${p.y}" r="3.2" fill="${mix(c,'#000000',.3)}"/>`}}
  return o}

