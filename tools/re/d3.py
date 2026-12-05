import sys, struct, capstone
exe=open(sys.argv[1],'rb').read()
hdr=struct.unpack_from('<H',exe,8)[0]*16
pages,last=struct.unpack_from('<HH',exe,4)[::-1][::-1]
blocks=struct.unpack_from('<H',exe,4)[0]; lastb=struct.unpack_from('<H',exe,2)[0]
end=blocks*512-(512-lastb if lastb else 0)
img=exe[hdr:end]
md=capstone.Cs(capstone.CS_ARCH_X86,capstone.CS_MODE_16)
a=int(sys.argv[2],16); n=int(sys.argv[3]) if len(sys.argv)>3 else 60
for i,ins in enumerate(md.disasm(img[a:a+0x800],a)):
    if i>=n: break
    print(f"{ins.address:05X}  {ins.bytes.hex():16} {ins.mnemonic} {ins.op_str}")
