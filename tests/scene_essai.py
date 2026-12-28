"""Tour en bois étalon pour le passage entre Blender et Unreal. Unité de départ en mètres."""
def tour():
    bois, clair, toit = [.26,.094,.035], [.49,.24,.08], [.11,.24,.25]
    actions = []
    def forme(nom, p, taille, couleur, kind="box", angle=None):
        actions.append(dict(kind=kind, label=nom, target=0, values=list(p)+list(taille)+couleur+(angle or [])))
    for i, (x, y) in enumerate([(-1,-1),(-1,1),(1,-1),(1,1)]):
        forme("Pilier"+str(i), [x,y,1.52],[.24,.24,3.04],bois)
        forme("Garde"+str(i),[x*1.12,y*1.12,3.9],[.16,.16,1.75],clair)
        forme("Socle"+str(i),[x,y,.17],[.4,.4,.34],[.24,.21,.17])
    forme("Terrasse",[0,0,3.04],[2.65,2.65,.21],clair)
    for i in [-1,1]:
        forme("RambardeX"+str(i),[i*1.12,0,3.72],[.13,2.4,.16],bois)
        forme("RambardeY"+str(i),[0,i*1.12,3.72],[2.4,.13,.16],bois)
        forme("Pignon"+str(i),[0,i*1.12,4.7],[2.68,.17,.22],bois)
        forme("Toiture"+str(i),[i*.8,0,5.1],[1.92,3.26,.15],toit,angle=[0,i*29,0])
        forme("Contreventement"+str(i),[i,0,1.6],[.11,.16,3.15],clair,angle=[-36,0,0])
    forme("Faitage",[0,0,5.55],[.2,3.3,.16],bois)
    forme("Lanterne",[0,0,4.22],[.42,.42,.55],[1,.52,.08],"cylinder")
    actions.append(dict(kind="point",target=0,label="Lueur",values=[0,-.4,4.1,130,1,.55,.23]))
    return actions
