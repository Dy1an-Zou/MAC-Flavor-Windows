// Render the unmodified, right-facing royal portrait as a single moving layer.
// node motion.cjs [path to the approved queen.png]  |  requires Node.js 22+ and FFmpeg on PATH
const fs = require('node:fs')
const path = require('node:path')
const {execFileSync} = require('node:child_process')
const source=process.argv[2] || path.join(__dirname,'queen.png')
const out=path.join(__dirname,'royal.gif')
const src=fs.readFileSync(source)
const sw=src.readUInt32BE(16),sh=src.readUInt32BE(20)
if(sw!==1254 || sh!==1254)throw Error('Expected the 1254 square approved portrait')
const run=(args,input)=>execFileSync('ffmpeg',['-hide_banner','-nostdin','-loglevel','error','-y',...args],{input,maxBuffer:64*1024*1024})
const W=500, N=48, fps=12, D=492
const layer=run(['-i',source,'-vf','scale='+D+':'+D+':flags=neighbor','-frames:v','1','-pix_fmt','rgba','-f','rawvideo','pipe:1'])
const {round,sin,cos,PI,abs}=Math,TAU=2*PI
const gold=[244,166,41],light=[255,224,111],white=[255,254,230]
function frame(i){
 const t=i/N,v=TAU*t
 const dx=4+round(4*sin(v)),dy=4+round(8*cos(v*2))
 const f=Buffer.alloc(W*W*4)
 // Integer translations only. Even at the height of the levitation cycle
 // the source's transparent margin keeps every visible pixel on screen.
 for(let y=0;y<D;y++){
  const yy=y+dy
  if(yy<0 || yy>=W)continue
  layer.copy(f,4*(yy*W+dx),y*D*4,(y+1)*D*4)
 }
 function box(x,y,w,h,color){
  for(let j=y;j<y+h;j++)for(let k=x;k<x+w;k++){
   const off=(j*W+k)*4
   f[off]=color[0];f[off+1]=color[1];f[off+2]=color[2];f[off+3]=255
  }
 }
 function star(x,y,p,g=4){
  if(p<=0||p>=1)return
  const n=round(3.6*sin(PI*p)),c=round(x)-g/2,b=round(y)-g/2
  for(let l=-n;l<=n;l++){
   const col=abs(l)===n?gold:abs(l)>1?light:white
   box(c,b+l*g,g,g,col)
   if(abs(l)<n)box(c+l*g,b,g,g,col)
  }
  if(n>=3)for(let d of [-1,1])for(let e of [-1,1])box(c+g*d,b+g*e,g,g,light)
  box(c,b,g,g,n===0?gold:white)
 }
 const sparkle=(x,y,start,count,g)=>star(x,y-4*sin(v),(i-start+N)%N/count,g)
 sparkle(61,211,40,21,6)
 sparkle(87,236,2,13,4)
 sparkle(439,90,25,20,6)
 sparkle(462,117,34,11,4)
 sparkle(35,306,20,16,4)
 sparkle(453,353,5,16,4)
 // Catch light at the white reflection of the existing ruby, leaving the
 // crown outline, antennae, eyes and smile completely unobstructed.
 const p=(i-10)/12
 if(p>0&&p<1){
  const x=dx+round(775*D/sw), y=dy+round(451*D/sh)
  const amp=sin(p*PI)
  const radius=round(amp*8)*4
  for(let d=-radius;d<=radius;d+=4){
   const c=abs(d)>radius*.7?light:white
   box(x-2,y+d-2,4,4,c)
   box(x+d-2,y-2,4,4,c)
  }
  if(amp>.72)for(const j of [-1,1])for(const k of [-1,1]){
   box(x+j*7-2,y+k*7-2,5,5,white)
   if(amp>.93)box(x+j*12-2,y+k*12-2,4,4,light)
  }
 }
 return f
}
if(!process.argv.includes('--sheets-only'))run(['-f','rawvideo','-pixel_format','rgba','-video_size',W+'x'+W,'-framerate',String(fps),'-i','pipe:0','-filter_complex','split[a][b];[a]palettegen=reserve_transparent=1:stats_mode=full:max_colors=155[p];[b][p]paletteuse=dither=none:alpha_threshold=128','-loop','0','-map_metadata','-1',out],Buffer.concat(Array.from({length:N},(_,i)=>frame(i))))
console.log(path.basename(out), W,N,N/fps, fs.statSync(out).size)

// The GIF already has a shared 155-color palette. Decode as displayed (including
// frame disposal), lay out the complete frames, and store indexed transparent PNGs.
// Pass --sheets-only after the input path to leave an existing GIF untouched.
const zlib=require('node:zlib')
const raw=run(['-i',out,'-fps_mode','passthrough','-f','rawvideo','-pix_fmt','rgba','pipe:1'])
if(raw.length!==W*W*N*4)throw Error('Unexpected number of decoded GIF frames')
const palette=new Map([[0,0]])
const colors=[255,255,255]
const indexed=Buffer.alloc(raw.length/4)
for(let n=0;n<indexed.length;n++){
 if(!raw[n*4+3])continue
 const rgba=raw.readUInt32BE(n*4)
 if(!palette.has(rgba)){
  if(palette.size>=256)throw Error('Expected a single global GIF palette')
  palette.set(rgba,palette.size)
  colors.push(raw[n*4],raw[n*4+1],raw[n*4+2])
 }
 indexed[n]=palette.get(rgba)
}
function u32(n){const b=Buffer.alloc(4);b.writeUInt32BE(n);return b}
function chunk(name,data) {
 const payload=Buffer.concat([Buffer.from(name),data])
 return Buffer.concat([u32(data.length),payload,u32(zlib.crc32(payload))])
}
function sheet(name,cols,rows,select) {
 const target=path.join(__dirname,name)
 const w=W*cols,h=W*rows
 const pixels=Buffer.alloc((w+1)*h)
 for(let cell=0;cell<cols*rows;cell++){
  const src=select?select[cell]:cell
  for(let y=0;y<W;y++){
   const from=(src*W+y)*W,to=(Math.floor(cell/cols)*W+y)*(w+1)+1+cell%cols*W
   indexed.copy(pixels,to,from,from+W)
  }
 }
 fs.writeFileSync(target,Buffer.concat([
  Buffer.from('89504e470d0a1a0a','hex'),
  chunk('IHDR',Buffer.concat([u32(w),u32(h),Buffer.from([8,3,0,0,0])])),
  chunk('PLTE',Buffer.from(colors)),chunk('tRNS',Buffer.from([0])),
  chunk('IDAT',zlib.deflateSync(pixels,{level:9})),chunk('IEND',Buffer.alloc(0))
 ]))
 console.log(name,w,h,fs.statSync(target).size)
}
sheet('queen-frames.png',8,6)
sheet('poses.png',3,1,[3,16,34])
